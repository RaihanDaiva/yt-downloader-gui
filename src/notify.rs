use std::process::{Command, Stdio};

const MAX_TITLE_CHARS: usize = 80;
const MAX_BODY_CHARS: usize = 180;

pub fn sanitize_notification_text(raw: &str, max_chars: usize) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let count = cleaned.chars().count();
    if count <= max_chars {
        cleaned
    } else {
        let truncated: String = cleaned.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", truncated.trim_end())
    }
}

pub fn send_desktop_notification(title: &str, body: &str) {
    let safe_title = sanitize_notification_text(title, MAX_TITLE_CHARS);
    let safe_body = sanitize_notification_text(body, MAX_BODY_CHARS);
    if safe_title.is_empty() && safe_body.is_empty() {
        return;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("notify-send")
            .args([
                "-a",
                "AVGet",
                "-i",
                "yt-downloader",
                "--",
                &safe_title,
                &safe_body,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "display notification (item 2 of argv) with title (item 1 of argv)",
                "-e",
                "end run",
                "--",
                &safe_title,
                &safe_body,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const SCRIPT: &str = r#"
$title = [System.Security.SecurityElement]::Escape($env:YT_DL_NOTIFY_TITLE)
$body = [System.Security.SecurityElement]::Escape($env:YT_DL_NOTIFY_BODY)
try {
  [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null
  [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] > $null
  $xml = New-Object Windows.Data.Xml.Dom.XmlDocument
  $xml.LoadXml("<toast><visual><binding template='ToastText02'><text id='1'>$title</text><text id='2'>$body</text></binding></visual></toast>")
  $toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
  [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('AVGet').Show($toast)
} catch {
  Add-Type -AssemblyName System.Windows.Forms
  $n = New-Object System.Windows.Forms.NotifyIcon
  $n.Icon = [System.Drawing.SystemIcons]::Information
  $n.Visible = $true
  $n.ShowBalloonTip(4000, $env:YT_DL_NOTIFY_TITLE, $env:YT_DL_NOTIFY_BODY, [System.Windows.Forms.ToolTipIcon]::Info)
  Start-Sleep -Seconds 5
  $n.Dispose()
}
"#;
        let _ = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                SCRIPT,
            ])
            .env("YT_DL_NOTIFY_TITLE", &safe_title)
            .env("YT_DL_NOTIFY_BODY", &safe_body)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_control_chars_and_truncates_long_text() {
        assert_eq!(
            sanitize_notification_text("Download\nComplete\t\r", 80),
            "Download Complete"
        );
        let long = "a".repeat(30);
        let out = sanitize_notification_text(&long, 10);
        assert_eq!(out.chars().count(), 10);
        assert!(out.ends_with('…'));
    }
}
