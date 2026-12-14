use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::io::IsTerminal;

mod tui;

const RED: &str = "\x1b[31m";
const YELLOW: &str = "\x1b[33m";
const RESET: &str = "\x1b[0m";

#[derive(Clone, serde::Serialize)]
pub(crate) struct Orphan {
    kind: String,
    path: String,
    target: String,
    reason: String,
}

fn is_broken_symlink(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(md) => md.file_type().is_symlink() && fs::metadata(path).is_err(),
        Err(_) => false,
    }
}

fn scan_path_dirs() -> Vec<Orphan> {
    let mut orphans = Vec::new();
    let mut seen = HashSet::new();
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            if dir.as_os_str().is_empty() || !seen.insert(dir.clone()) {
                continue;
            }
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let p = entry.path();
                if is_broken_symlink(&p) {
                    let target = fs::read_link(&p)
                        .map(|t| t.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    orphans.push(Orphan {
                        kind: "symlink".into(),
                        path: p.to_string_lossy().into_owned(),
                        target,
                        reason: "target missing".into(),
                    });
                }
            }
        }
    }
    orphans
}

fn scan_systemd_user_units() -> Vec<Orphan> {
    let mut orphans = Vec::new();
    let Ok(out) = Command::new("systemctl")
        .args(["--user", "list-unit-files", "--type=service", "--no-legend", "--no-pager"])
        .output()
    else {
        return orphans;
    };
    if !out.status.success() {
        return orphans;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some(unit) = line.split_whitespace().next() else { continue };
        if !unit.ends_with(".service") {
            continue;
        }
        let Ok(cat) = Command::new("systemctl").args(["--user", "cat", unit]).output() else {
            continue;
        };
        if !cat.status.success() {
            continue;
        }
        for l in String::from_utf8_lossy(&cat.stdout).lines() {
            let t = l.trim();
            if let Some(rest) = t.strip_prefix("ExecStart=") {
                if let Some(bin_raw) = rest.split_whitespace().next() {
                    let unquoted = bin_raw.trim_matches('"');
                    // 展开 systemd specifiers：%h = 用户 home，%% = 字面 %
                    let home = env::var("HOME").unwrap_or_default();
                    let bin_owned = unquoted
                        .replace("%h", &home)
                        .replace("%%", "%");
                    // "-cmd" 表示忽略启动失败；":cmd" 表示 D-Bus 激活，均由 systemd/总线兜底，跳过
                    let bin = bin_owned.strip_prefix('-').unwrap_or(&bin_owned).to_string();
                    if bin.starts_with(':') {
                        break;
                    }
                    let resolved = if Path::new(&bin).is_absolute() {
                        PathBuf::from(&bin)
                    } else {
                        match which(&bin) {
                            Some(p) => p,
                            None => {
                                orphans.push(Orphan {
                                    kind: "unit".into(),
                                    path: unit.into(),
                                    target: bin.into(),
                                    reason: "ExecStart binary not found".into(),
                                });
                                break;
                            }
                        }
                    };
                    if !resolved.exists() {
                        orphans.push(Orphan {
                            kind: "unit".into(),
                            path: unit.into(),
                            target: bin.into(),
                            reason: "ExecStart binary not found".into(),
                        });
                    }
                }
                break;
            }
        }
    }
    orphans
}

fn which(bin: &str) -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    env::split_paths(&paths)
        .map(|d| d.join(bin))
        .find(|p| p.is_file())
}

fn history_path() -> PathBuf {
    let home = env::var("HOME").unwrap_or_default();
    Path::new(&home).join(".local/share/orphan-cleanup/history.log")
}

pub(crate) fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

pub(crate) fn scan_all() -> Vec<Orphan> {
    let mut orphans = scan_path_dirs();
    orphans.extend(scan_systemd_user_units());
    orphans
}

fn append_history(orphans: &[Orphan]) {
    if let Some(dir) = history_path().parent() {
        let _ = fs::create_dir_all(dir);
    }
    let record = serde_json::json!({
        "time": chrono::Utc::now().to_rfc3339(),
        "action": "remove",
        "orphans": orphans,
    });
    use std::io::Write;
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(history_path()) {
        let _ = writeln!(f, "{record}");
    }
}

fn print_history(limit: usize) {
    let Ok(data) = fs::read_to_string(history_path()) else {
        println!("没有历史记录");
        return;
    };
    let lines: Vec<&str> = data.lines().collect();
    let start = lines.len().saturating_sub(limit);
    for l in &lines[start..] {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(l) {
            let count = v["orphans"].as_array().map(|a| a.len()).unwrap_or(0);
            println!(
                "{}  {}  {} 条",
                v["time"].as_str().unwrap_or("?"),
                v["action"].as_str().unwrap_or("?"),
                count
            );
        }
    }
}

fn print_list(orphans: &[Orphan]) {
    for o in orphans {
        let color = if o.kind == "unit" { YELLOW } else { RED };
        println!(
            "{color}{}{RESET}  {}  ->  {}  ({})",
            o.kind, o.path, o.target, o.reason
        );
    }
    println!("\n共 {} 条孤儿", orphans.len());
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: oc <scan|remove|history>");
        std::process::exit(1);
    }
    match args[1].as_str() {
        "scan" => {
            let mut orphans = scan_path_dirs();
            orphans.extend(scan_systemd_user_units());
            if args.iter().any(|a| a == "--json") {
                println!("{}", serde_json::to_string_pretty(&orphans).unwrap());
            } else if args.iter().any(|a| a == "--tui")
                && std::io::stdin().is_terminal()
                && std::io::stdout().is_terminal()
            {
                if let Err(e) = tui::run_tui(orphans) {
                    eprintln!("TUI 启动失败: {e}");
                    std::process::exit(1);
                }
            } else {
                print_list(&orphans);
            }
        }
        "remove" => {
            let orphans = scan_path_dirs();
            let links: Vec<Orphan> = orphans.into_iter().filter(|o| o.kind == "symlink").collect();
            if links.is_empty() {
                println!("没有可删除的孤儿软链");
                return;
            }
            let dry_run = args.iter().any(|a| a == "--dry-run");
            let yes = args.iter().any(|a| a == "--yes");
            println!("将删除以下软链:");
            print_list(&links);
            if dry_run {
                return;
            }
            if !yes {
                print!("输入 yes 确认删除: ");
                use std::io::Write;
                std::io::stdout().flush().unwrap();
                let mut line = String::new();
                std::io::stdin().read_line(&mut line).unwrap();
                if line.trim() != "yes" {
                    println!("已取消");
                    std::process::exit(1);
                }
            }
            let mut removed = Vec::new();
            for o in &links {
                match fs::remove_file(&o.path) {
                    Ok(_) => {
                        println!("已删除 {}", o.path);
                        removed.push(o.clone());
                    }
                    Err(e) => eprintln!("删除失败 {}: {e}", o.path),
                }
            }
            append_history(&removed);
        }
        "history" => {
            let limit: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(20);
            print_history(limit);
        }
        other => {
            eprintln!("未知子命令: {other}");
            std::process::exit(1);
        }
    }
}
