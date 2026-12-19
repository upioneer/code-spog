Output demo.gif
Require "target/wsl/debug/code-spog"

Set FontSize 15
Set Width 1200
Set Height 800
Set Padding 20
Set Framerate 30

# Sanitized capture invariant: all setup stays hidden and uses /tmp/vhs-demo.
Hide
Type `rm -rf /tmp/vhs-demo && mkdir -p /tmp/vhs-demo/projects/demo-api/.skills /tmp/vhs-demo/projects/demo-web /tmp/vhs-demo/dotfiles /tmp/vhs-demo/xdg-config/code-spog /tmp/vhs-demo/xdg-data /tmp/vhs-demo/fakehome`
Enter
Type `cat << 'EOF' > /tmp/vhs-demo/projects/demo-api/.skills/.lockfile.json`
Enter
Type `{"lockfileVersion":1,"scaffoldVersion":"7.53.0","skills":[{"slug":"ratatui"},{"slug":"github"},{"slug":"tui-tools"},{"slug":"changelog-plus"}]}`
Enter
Type `EOF`
Enter
Type `git -C /tmp/vhs-demo/projects/demo-api init -b main >/dev/null 2>&1`
Enter
Type `cat << 'EOF' > /tmp/vhs-demo/xdg-config/code-spog/config.toml`
Enter
Type `onboarding_complete = false`
Enter
Type `parent_folders = ["/tmp/vhs-demo/projects"]`
Enter
Type `pinned_paths = ["/tmp/vhs-demo/dotfiles"]`
Enter
Type `default_harness = "bash"`
Enter
Type `sidebar_open = true`
Enter
Type `theme_sync_code_scaffold = false`
Enter
Type `theme = "default"`
Enter
Type `EOF`
Enter
Type `cat << 'EOF' > /tmp/vhs-demo/fakehome/.bashrc`
Enter
Type `PS1='$ '`
Enter
Type `PROMPT_COMMAND=`
Enter
Type `EOF`
Enter
Type `touch /tmp/vhs-demo/fakehome/.sudo_as_admin_successful`
Enter
Type `cp target/wsl/debug/code-spog /tmp/vhs-demo/code-spog && cd /tmp/vhs-demo && export XDG_CONFIG_HOME=/tmp/vhs-demo/xdg-config XDG_DATA_HOME=/tmp/vhs-demo/xdg-data HOME=/tmp/vhs-demo/fakehome && clear`
Enter
Sleep 2s
Show

Type `./code-spog`
Enter
Sleep 2500ms
Screenshot demo_splash.png

# Advance through 3-step Setup (Folders -> Default Agent -> Ready) into Launcher
Enter
Sleep 700ms
Enter
Sleep 700ms
Enter
Sleep 1200ms

# Select demo-api and switch Layout Recipe to Agent + Utility (70/30)
Down
Sleep 600ms
Type "l"
Sleep 500ms
Type "l"
Sleep 1s
Screenshot demo_main.png

# Launch workspace with 70/30 split panes and default-open Unified Sidebar
Enter
Sleep 2500ms
Type `echo "Code SPOG v0.5.0 Ready"`
Enter
Sleep 1500ms
Screenshot demo_final.png
Sleep 1s
