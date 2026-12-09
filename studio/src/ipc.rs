//! Zero-port, zero-firewall file IPC (`ctl`) so AI agents can drive a live open
//! unfr0zen Theme Studio window and inspect its live rendering state.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const CMD_FILE: &str = ".studio-cmd.json";
const STATE_FILE: &str = ".studio-state.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CtlCommand {
    pub seq: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hvac: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dial_px: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring_steps: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<String>,
    #[serde(default)]
    pub reload: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LiveState {
    pub last_seq: u64,
    pub updated_epoch_ms: u64,
    pub workspace: String,
    pub page: String,
    pub theme: String,
    pub origin: String,
    pub mode: String,
    pub hvac: String,
    pub unit: String,
    pub dial_px: u32,
    pub condition: String,
    pub animating: bool,
    pub frame_ms: f32,
    pub reload_count: u32,
    pub error: Option<String>,
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Polled by the GUI every 250ms: reads and deletes `.studio-cmd.json` if present.
pub fn poll_command(workspace: &Path) -> Option<CtlCommand> {
    let path = workspace.join(CMD_FILE);
    let bytes = fs::read(&path).ok()?;
    let _ = fs::remove_file(&path);
    serde_json::from_slice(&bytes).ok()
}

/// Written by the GUI after executing a command or when state updates.
pub fn write_state(workspace: &Path, state: &LiveState) {
    let path = workspace.join(STATE_FILE);
    let tmp = workspace.join(".studio-state.tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(state) {
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

pub fn read_state(workspace: &Path) -> Result<LiveState, String> {
    let path = workspace.join(STATE_FILE);
    let bytes = fs::read(&path).map_err(|_| {
        format!(
            "No running unfr0zen Theme Studio window detected in {} (launch Studio first)",
            workspace.display()
        )
    })?;
    serde_json::from_slice(&bytes).map_err(|e| format!("Invalid studio state JSON: {e}"))
}

/// Used by `unfr0zen-theme-studio ctl ...`: sends a command to the open GUI window
/// and waits up to 2.5s for acknowledgment.
pub fn send_command_and_wait(workspace: &Path, mut cmd: CtlCommand) -> Result<LiveState, String> {
    let seq = now_epoch_ms();
    cmd.seq = seq;
    let cmd_path = workspace.join(CMD_FILE);
    let tmp_path = workspace.join(".studio-cmd.tmp");
    let payload = serde_json::to_vec_pretty(&cmd).map_err(|e| e.to_string())?;
    fs::write(&tmp_path, payload).map_err(|e| format!("Failed to write command: {e}"))?;
    fs::rename(&tmp_path, &cmd_path).map_err(|e| format!("Failed to dispatch command: {e}"))?;

    let deadline = Instant::now() + Duration::from_millis(2500);
    while Instant::now() < deadline {
        if let Ok(state) = read_state(workspace) {
            if state.last_seq >= seq {
                // If a screenshot was requested, wait briefly until the file appears on disk.
                if let Some(ref shot) = cmd.screenshot {
                    let shot_path = Path::new(shot);
                    let shot_deadline = Instant::now() + Duration::from_millis(1200);
                    while !shot_path.is_file() && Instant::now() < shot_deadline {
                        std::thread::sleep(Duration::from_millis(40));
                    }
                }
                return Ok(state);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = fs::remove_file(&cmd_path);
    Err(format!(
        "Timed out waiting for unfr0zen Theme Studio window in {} — make sure Studio is open",
        workspace.display()
    ))
}

/// Best-effort live notification for an open Studio window (e.g. after `new <id>`).
/// Returns `true` if a running Studio window acknowledged the command within 500ms.
pub fn try_notify_running(workspace: &Path, mut cmd: CtlCommand) -> bool {
    if !workspace.join(STATE_FILE).is_file() {
        return false;
    }
    let seq = now_epoch_ms();
    cmd.seq = seq;
    let cmd_path = workspace.join(CMD_FILE);
    let tmp_path = workspace.join(".studio-cmd.tmp");
    let Ok(payload) = serde_json::to_vec_pretty(&cmd) else {
        return false;
    };
    if fs::write(&tmp_path, payload).is_err() || fs::rename(&tmp_path, &cmd_path).is_err() {
        return false;
    }
    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        if let Ok(state) = read_state(workspace) {
            if state.last_seq >= seq {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let _ = fs::remove_file(&cmd_path);
    false
}
