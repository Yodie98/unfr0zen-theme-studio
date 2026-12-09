//! SSH-only thermostat deployment and `.tar.gz` bundle export for unfr0zen Theme Studio.

use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct SshConfig {
    pub host: String,
    pub port: u16,
    pub password: String,
}

impl Default for SshConfig {
    fn default() -> Self {
        Self {
            host: std::env::var("NEST_HOST").unwrap_or_default(),
            port: 22,
            password: std::env::var("NEST_SSH_PASS").unwrap_or_else(|_| "unfr0zen".into()),
        }
    }
}

impl SshConfig {
    pub fn host_only(&self) -> Result<String, String> {
        let trimmed = self.host.trim();
        if trimmed.is_empty() {
            return Err("Enter a thermostat IP address".into());
        }
        if trimmed.contains(char::is_whitespace) {
            return Err("Host cannot contain spaces".into());
        }
        Ok(match trimmed.split_once('@') {
            Some((_, h)) => h.to_string(),
            None => trimmed.to_string(),
        })
    }

    pub fn target(&self) -> Result<String, String> {
        let trimmed = self.host.trim();
        if trimmed.is_empty() {
            return Err("Enter a thermostat IP address".into());
        }
        if trimmed.contains(char::is_whitespace) {
            return Err("Host cannot contain spaces".into());
        }
        if trimmed.contains('@') {
            Ok(trimmed.to_string())
        } else {
            Ok(format!("root@{trimmed}"))
        }
    }
}

/// Fast non-blocking TCP probe on `<host>:<port>` to detect when a sleeping Nest wakes up.
pub fn tcp_probe(cfg: &SshConfig, timeout: Duration) -> bool {
    let Ok(host) = cfg.host_only() else { return false };
    let Ok(addrs) = (host.as_str(), cfg.port).to_socket_addrs() else {
        return false;
    };
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, timeout).is_ok() {
            return true;
        }
    }
    false
}

/// Runs a single command over SSH and returns stdout.
pub fn run_ssh(cfg: &SshConfig, remote_cmd: &str) -> Result<String, String> {
    let askpass = AskPassGuard::create(&cfg.password)?;
    let mut cmd = ssh_command(cfg, &askpass, remote_cmd)?;
    let out = cmd.output().map_err(|e| format!("Failed to run ssh: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "SSH command failed".into() } else { err });
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Activates an already-installed theme on the thermostat (or `"stock"`).
pub fn activate_theme(cfg: &SshConfig, theme_id: &str) -> Result<String, String> {
    if theme_id != "stock" {
        validate_theme_id(theme_id)?;
    }
    let remote = format!(
        "set -e; printf '%s\\n' '{theme_id}' > /media/data/nestlocal.theme; \
         if [ -d /var/run/unfr0zen ]; then printf '%s\\n' '{theme_id}' > /var/run/unfr0zen/theme.request; fi"
    );
    run_ssh(cfg, &remote)?;
    Ok(format!("Activated theme '{theme_id}' on thermostat"))
}

/// Safely removes a theme directory from `/media/scratch/.unfr0zen/themes/<id>`.
/// If it is currently active on the thermostat, switches back to `stock` first.
pub fn remove_remote_theme(cfg: &SshConfig, theme_id: &str) -> Result<String, String> {
    validate_theme_id(theme_id)?;
    if theme_id == "common" || theme_id == "stock" {
        return Err(format!("Refusing to delete protected theme '{theme_id}'"));
    }
    let remote = format!(
        "set -e; \
         cur=$(cat /media/data/nestlocal.theme 2>/dev/null | tr -d '\\r\\n' | tr '[:upper:]' '[:lower:]'); \
         want=$(printf '%s' '{theme_id}' | tr '[:upper:]' '[:lower:]'); \
         if [ \"$cur\" = \"$want\" ]; then \
           printf 'stock\\n' > /media/data/nestlocal.theme; \
           if [ -d /var/run/unfr0zen ]; then printf 'stock\\n' > /var/run/unfr0zen/theme.request; fi; \
         fi; \
         rm -rf '/media/scratch/.unfr0zen/themes/{theme_id}'"
    );
    run_ssh(cfg, &remote)?;
    Ok(format!("Removed theme '{theme_id}' from thermostat"))
}

/// Cleanly restarts `nestlocal` on the thermostat via its init script.
pub fn restart_nestlocal(cfg: &SshConfig) -> Result<String, String> {
    run_ssh(cfg, "/etc/init.d/nestlocal restart")?;
    Ok("Restarted nestlocal on thermostat".into())
}

struct AskPassGuard {
    path: Option<PathBuf>,
}

impl AskPassGuard {
    fn create(password: &str) -> Result<Self, String> {
        if password.is_empty() {
            return Ok(Self { path: None });
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = std::env::temp_dir().join(format!(
                "unfr0zen-studio-askpass-{}-{}.sh",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            ));
            let escaped = password.replace('\'', "'\\''");
            let body = format!("#!/bin/sh\nprintf '%s\\n' '{escaped}'\n");
            std::fs::write(&file, body).map_err(|e| format!("failed to prepare ssh askpass: {e}"))?;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("failed to secure ssh askpass: {e}"))?;
            Ok(Self { path: Some(file) })
        }
        #[cfg(windows)]
        {
            let file = std::env::temp_dir().join(format!(
                "unfr0zen-studio-askpass-{}-{}.cmd",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            ));
            let mut escaped = String::with_capacity(password.len());
            for ch in password.chars() {
                match ch {
                    '%' => escaped.push_str("%%"),
                    '^' | '&' | '|' | '<' | '>' => {
                        escaped.push('^');
                        escaped.push(ch);
                    }
                    _ => escaped.push(ch),
                }
            }
            let body = format!("@echo off\r\necho {escaped}\r\n");
            std::fs::write(&file, body).map_err(|e| format!("failed to prepare ssh askpass: {e}"))?;
            Ok(Self { path: Some(file) })
        }
        #[cfg(not(any(unix, windows)))]
        {
            Ok(Self { path: None })
        }
    }

    fn apply(&self, cmd: &mut Command) {
        if let Some(path) = &self.path {
            cmd.env("SSH_ASKPASS", path)
                .env("SSH_ASKPASS_REQUIRE", "force")
                .env("DISPLAY", ":0");
        }
    }
}

impl Drop for AskPassGuard {
    fn drop(&mut self) {
        if let Some(path) = &self.path {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn ssh_command(cfg: &SshConfig, askpass: &AskPassGuard, remote_cmd: &str) -> Result<Command, String> {
    let target = cfg.target()?;
    let mut cmd = Command::new("ssh");
    askpass.apply(&mut cmd);
    let known_hosts = if cfg!(windows) {
        "UserKnownHostsFile=NUL"
    } else {
        "UserKnownHostsFile=/dev/null"
    };
    cmd.args([
        "-o",
        "StrictHostKeyChecking=no",
        "-o",
        known_hosts,
        "-o",
        "ConnectTimeout=5",
        "-p",
        &cfg.port.to_string(),
        &target,
        remote_cmd,
    ]);
    Ok(cmd)
}

fn validate_theme_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(format!("Invalid theme id '{id}' (letters, digits, '-' and '_' only)"));
    }
    Ok(())
}

/// Verifies SSH reachability and checks the unfr0zen themes folder on the thermostat.
pub fn test_connection(cfg: &SshConfig) -> Result<String, String> {
    let askpass = AskPassGuard::create(&cfg.password)?;
    let remote = "set -e; d=/media/scratch/.unfr0zen/themes; if [ -d \"$d\" ]; then n=$(ls -1 \"$d\" | wc -l | tr -d ' '); echo \"connected:$n\"; else echo \"connected:missing\"; fi";
    let mut cmd = ssh_command(cfg, &askpass, remote)?;
    let out = cmd.output().map_err(|e| format!("Failed to run ssh: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "SSH connection failed".into() } else { err });
    }
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let target = cfg.target()?;
    if let Some(rest) = stdout.strip_prefix("connected:") {
        if rest == "missing" {
            Ok(format!("Connected to {target} (themes folder will be created on deploy)"))
        } else {
            Ok(format!("Connected to {target} · {rest} entries in /media/scratch/.unfr0zen/themes"))
        }
    } else {
        Ok(format!("Connected to {target}"))
    }
}

/// Streams a theme directory over SSH into `/media/scratch/.unfr0zen/themes/<id>` and activates it.
pub fn deploy_theme(cfg: &SshConfig, theme_dir: &Path, theme_id: &str) -> Result<String, String> {
    deploy_theme_with_options(cfg, theme_dir, theme_id, true)
}

/// Streams a theme directory over SSH; if `activate` is false, only reloads if already active.
pub fn deploy_theme_with_options(
    cfg: &SshConfig,
    theme_dir: &Path,
    theme_id: &str,
    activate: bool,
) -> Result<String, String> {
    validate_theme_id(theme_id)?;
    if !theme_dir.join("theme.lua").is_file() {
        return Err(format!("theme.lua not found in {}", theme_dir.display()));
    }

    let askpass = AskPassGuard::create(&cfg.password)?;
    let remote_dir = format!("/media/scratch/.unfr0zen/themes/{theme_id}");
    let tmp_dir = format!("/media/scratch/.unfr0zen/themes/.{theme_id}.new");
    let activate_cmd = if activate {
        format!("if [ -d /var/run/unfr0zen ]; then printf '%s\\n' '{theme_id}' > /var/run/unfr0zen/theme.request; fi")
    } else {
        format!(
            "if [ -d /var/run/unfr0zen ]; then cur=$(cat /var/run/unfr0zen/theme.status 2>/dev/null || true); \
             if [ \"$cur\" = '{theme_id}' ]; then printf '%s\\n' '{theme_id}' > /var/run/unfr0zen/theme.request; fi; fi"
        )
    };
    let remote = format!(
        "set -e; mkdir -p /media/scratch/.unfr0zen/themes; rm -rf '{tmp_dir}'; mkdir -p '{tmp_dir}'; \
         tar -C '{tmp_dir}' -xf -; rm -rf '{remote_dir}'; mv '{tmp_dir}' '{remote_dir}'; sync; {activate_cmd}"
    );

    let mut tar = Command::new("tar");
    tar.env("COPYFILE_DISABLE", "1")
        .arg("--exclude=.DS_Store")
        .arg("-C")
        .arg(theme_dir)
        .args(["-cf", "-", "."])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut tar_child = tar.spawn().map_err(|e| format!("Failed to run tar: {e}"))?;
    let tar_stdout = tar_child.stdout.take().ok_or("Failed to capture tar output")?;

    let mut ssh = ssh_command(cfg, &askpass, &remote)?;
    ssh.stdin(Stdio::from(tar_stdout)).stdout(Stdio::piped()).stderr(Stdio::piped());
    let ssh_out = ssh.output().map_err(|e| format!("Failed to run ssh: {e}"))?;
    let tar_out = tar_child.wait_with_output().map_err(|e| format!("tar failed: {e}"))?;

    if !tar_out.status.success() {
        let err = String::from_utf8_lossy(&tar_out.stderr).trim().to_string();
        return Err(format!("tar failed: {err}"));
    }
    if !ssh_out.status.success() {
        let err = String::from_utf8_lossy(&ssh_out.stderr).trim().to_string();
        return Err(if err.is_empty() { "SSH deploy failed".into() } else { err });
    }
    Ok(format!("Deployed & activated '{theme_id}' on {}", cfg.target()?))
}

/// Switches the thermostat back to the built-in Stock Nest dial.
pub fn activate_stock(cfg: &SshConfig) -> Result<String, String> {
    let askpass = AskPassGuard::create(&cfg.password)?;
    let remote = "set -e; if [ -d /var/run/unfr0zen ]; then printf 'stock\\n' > /var/run/unfr0zen/theme.request; else echo 'unfr0zen not running' >&2; exit 1; fi";
    let mut cmd = ssh_command(cfg, &askpass, remote)?;
    let out = cmd.output().map_err(|e| format!("Failed to run ssh: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "Failed to switch to stock".into() } else { err });
    }
    Ok(format!("Switched {} back to Stock dial", cfg.target()?))
}

/// Exports a clean `.tar.gz` archive to `out_path`.
pub fn export_tarball(theme_dir: &Path, theme_id: &str, out_path: &Path) -> Result<PathBuf, String> {
    validate_theme_id(theme_id)?;
    if !theme_dir.join("theme.lua").is_file() {
        return Err(format!("theme.lua not found in {}", theme_dir.display()));
    }
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let parent = theme_dir.parent().ok_or("Theme directory has no parent")?;
    let out = Command::new("tar")
        .env("COPYFILE_DISABLE", "1")
        .arg("--exclude=.DS_Store")
        .arg("-C")
        .arg(parent)
        .arg("-czf")
        .arg(out_path)
        .arg(theme_id)
        .output()
        .map_err(|e| format!("Failed to run tar: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Archive export failed: {err}"));
    }
    Ok(out_path.to_path_buf())
}
