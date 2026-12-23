# Command-line interface

The Scout binary doubles as a headless command-line tool. It uses the same database, settings, AI provider and notification channels as the desktop app, so configure everything in the app first and then automate scans from a script, cron job or task scheduler.

## Commands

```
scout scan [--topic ID]
scout topics
scout backup FILE [--no-documents]
```

| Command | What it does |
| ------- | ------------ |
| `scout topics` | Lists your topics with their ids. |
| `scout scan` | Scans every enabled topic once: collect, triage, download, analyze and notify, exactly like a scheduled scan in the app. Progress and log lines are printed to the terminal. |
| `scout scan --topic ID` | Scans one topic only. Get the id from `scout topics`. |
| `scout backup FILE` | Writes everything Scout keeps to one zip file, as **Back up…** in the app does. `--no-documents` leaves the downloaded documents out. API keys are never included. Restoring is done in the app. |

Notifications go to the topic's channels as usual, and after its scans `scout scan` also sends the daily and weekly digests that are due and what quiet hours or the hourly limit held back, so a cron job needs no running app. Desktop notifications are not shown in CLI mode; digests and held-back notifications for the desktop channel wait until the app runs. Run `scout --help` for the full usage.

## Where is the binary?

| Install | Path |
| ------- | ---- |
| Windows (.msi) | `C:\Program Files\Scout\Scout.exe` |
| Windows (setup .exe) | `%LOCALAPPDATA%\Scout\Scout.exe` (or the folder you chose) |
| macOS | `/Applications/Scout.app/Contents/MacOS/Scout` |
| Linux (.deb, .rpm) | `/usr/bin/scout` |
| Linux (AppImage) | the AppImage itself: `./Scout_<version>_amd64.AppImage topics` |
| From source | `src-tauri/target/release/scout` |

On macOS you may want an alias: `alias scout=/Applications/Scout.app/Contents/MacOS/Scout`.

## Scheduling examples

The desktop app already scans on each topic's schedule while it runs. Use the CLI when you prefer not to keep the app open, or on a machine where it runs unattended.

Linux / macOS, every 3 hours with cron (`crontab -e`):

```cron
0 */3 * * * /usr/bin/scout scan >> "$HOME/.scout-cron.log" 2>&1
```

On Linux the keychain (Secret Service) must be unlocked for Scout to read your keys, which is normally the case in a logged-in desktop session but not in a pure SSH or boot-time session.

Set `SCOUT_HOME` to point the CLI (and the app) at a different data folder, for example to keep a separate test setup.

Windows, every 3 hours with Task Scheduler (PowerShell):

```powershell
$action  = New-ScheduledTaskAction -Execute "C:\Program Files\Scout\Scout.exe" -Argument "scan"
$trigger = New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Hours 3)
Register-ScheduledTask -TaskName "Scout scan" -Action $action -Trigger $trigger
```

Scan a single topic every morning at 7:00 (cron):

```cron
0 7 * * * /usr/bin/scout scan --topic 3
```
