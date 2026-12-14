package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"os/exec"
	"strings"
	"syscall"
	"time"
)

type Orphan struct {
	Kind   string `json:"kind"`
	Path   string `json:"path"`
	Target string `json:"target"`
	Reason string `json:"reason"`
}

const (
	red    = "\033[31m"
	green  = "\033[32m"
	yellow = "\033[33m"
	reset  = "\033[0m"
)

func isBrokenSymlink(path string) bool {
	fi, err := os.Lstat(path)
	if err != nil || fi.Mode()&os.ModeSymlink == 0 {
		return false
	}
	_, statErr := os.Stat(path)
	return os.IsNotExist(statErr)
}

func scanPathDirs() []Orphan {
	var orphans []Orphan
	seen := map[string]bool{}
	for _, dir := range filepath.SplitList(os.Getenv("PATH")) {
		if dir == "" || seen[dir] {
			continue
		}
		seen[dir] = true
		entries, err := os.ReadDir(dir)
		if err != nil {
			continue
		}
		for _, e := range entries {
			p := filepath.Join(dir, e.Name())
			if isBrokenSymlink(p) {
				target, _ := os.Readlink(p)
				orphans = append(orphans, Orphan{"symlink", p, target, "target missing"})
			}
		}
	}
	return orphans
}

func scanSystemdUserUnits() []Orphan {
	var orphans []Orphan
	out, err := exec.Command("systemctl", "--user", "list-units", "--type=service", "--no-legend", "--no-pager").Output()
	if err != nil {
		return orphans
	}
	for _, line := range strings.Split(string(out), "\n") {
		fields := strings.Fields(line)
		if len(fields) == 0 || !strings.HasSuffix(fields[0], ".service") {
			continue
		}
		unit := fields[0]
		catOut, err := exec.Command("systemctl", "--user", "cat", unit).Output()
		if err != nil {
			continue
		}
		for _, l := range strings.Split(string(catOut), "\n") {
			t := strings.TrimSpace(l)
			if strings.HasPrefix(t, "ExecStart=") {
				argv0 := strings.Fields(strings.TrimPrefix(t, "ExecStart="))
				if len(argv0) > 0 {
					bin := argv0[0]
					if _, lookErr := exec.LookPath(bin); lookErr != nil {
						if _, statErr := os.Stat(bin); os.IsNotExist(statErr) {
							orphans = append(orphans, Orphan{"unit", unit, bin, "ExecStart binary not found"})
						}
					}
				}
				break
			}
		}
	}
	return orphans
}

func scanAll() []Orphan {
	return append(scanPathDirs(), scanSystemdUserUnits()...)
}

func historyPath() string {
	home, _ := os.UserHomeDir()
	return filepath.Join(home, ".local", "share", "orphan-cleanup", "history.log")
}

func appendHistory(action string, orphans []Orphan) {
	p := historyPath()
	_ = os.MkdirAll(filepath.Dir(p), 0o755)
	f, err := os.OpenFile(p, os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o644)
	if err != nil {
		return
	}
	defer f.Close()
	data, _ := json.Marshal(map[string]any{
		"time":    time.Now().UTC().Format(time.RFC3339),
		"action":  action,
		"orphans": orphans,
	})
	f.Write(append(data, '\n'))
}

func printHistory(limit int) {
	data, err := os.ReadFile(historyPath())
	if err != nil {
		fmt.Println("没有历史记录")
		return
	}
	lines := strings.Split(strings.TrimSpace(string(data)), "\n")
	if len(lines) > limit {
		lines = lines[len(lines)-limit:]
	}
	for _, l := range lines {
		var rec struct {
			Time   string   `json:"time"`
			Action string   `json:"action"`
			Count  int      `json:"-"`
		}
		if err := json.Unmarshal([]byte(l), &rec); err != nil {
			continue
		}
		var orphanList []Orphan
		json.Unmarshal([]byte(l), &struct {
			Orphans *[]Orphan `json:"orphans"`
		}{Orphans: &orphanList})
		fmt.Printf("%s  %s  %d 条\n", rec.Time, rec.Action, len(orphanList))
	}
}

func printList(orphans []Orphan) {
	for _, o := range orphans {
		color := red
		if o.Kind == "unit" {
			color = yellow
		}
		fmt.Printf("%s%s%s  %s  ->  %s  (%s)\n", color, o.Kind, reset, o.Path, o.Target, o.Reason)
	}
	fmt.Printf("\n共 %d 条孤儿\n", len(orphans))
}

func main() {
	if len(os.Args) < 2 {
		fmt.Fprintln(os.Stderr, "用法: oc <scan|remove|history>")
		os.Exit(1)
	}
	switch os.Args[1] {
	case "scan":
		orphans := scanAll()
		printList(orphans)
		if len(os.Args) > 2 && os.Args[2] == "--json" {
			data, _ := json.MarshalIndent(orphans, "", "  ")
			fmt.Println(string(data))
		}
	case "remove":
		orphans := scanAll()
		var links []Orphan
		for _, o := range orphans {
			if o.Kind == "symlink" {
				links = append(links, o)
			}
		}
		if len(links) == 0 {
			fmt.Println("没有可删除的孤儿软链")
			return
		}
		dryRun := false
		yes := false
		for _, a := range os.Args[2:] {
			if a == "--dry-run" {
				dryRun = true
			}
			if a == "--yes" {
				yes = true
			}
		}
		fmt.Println("将删除以下软链:")
		printList(links)
		if dryRun {
			return
		}
		if !yes {
			fmt.Print("输入 yes 确认删除: ")
			r := bufio.NewReader(os.Stdin)
			line, _ := r.ReadString('\n')
			if strings.TrimSpace(line) != "yes" {
				fmt.Println("已取消")
				os.Exit(1)
			}
		}
		var removed []Orphan
		for _, o := range links {
			if err := syscall.Unlink(o.Path); err != nil {
				fmt.Fprintf(os.Stderr, "删除失败 %s: %v\n", o.Path, err)
			} else {
				fmt.Printf("已删除 %s\n", o.Path)
				removed = append(removed, o)
			}
		}
		appendHistory("remove", removed)
	case "history":
		limit := 20
		if len(os.Args) > 2 {
			fmt.Sscanf(os.Args[2], "%d", &limit)
		}
		printHistory(limit)
	default:
		fmt.Fprintf(os.Stderr, "未知子命令: %s\n", os.Args[1])
		os.Exit(1)
	}
}
