//! Echo cancellation (Linux / PipeWire): lets the wake word hear "Дикси" while
//! Dixie (or the game) is talking through the speakers.
//!
//! Runs a private `pipewire -c <conf>` instance (like Valve's filter-chain) that
//! loads module-echo-cancel with the WebRTC canceller in monitor mode: the echo
//! reference is the monitor of the default sink, so everything that goes to the
//! speakers is removed from the mic, with no need to route playback through it.
//! The mic is then captured from the `dixie.aec.source` node. Nothing persists:
//! the nodes disappear with the child process.

use anyhow::{bail, Context, Result};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const SOURCE: &str = "dixie.aec.source";

/// 2048 samples (~43 ms): a 10 ms quantum would make PipeWire run the whole graph,
/// game included, in small chunks. The WebRTC delay estimator copes with this.
const CONF: &str = r#"context.properties = { log.level = 1 }
context.spa-libs = {
    audio.convert.* = audioconvert/libspa-audioconvert
    support.*       = support/libspa-support
}
context.modules = [
    { name = libpipewire-module-rt flags = [ ifexists nofail ] }
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-adapter }
    { name = libpipewire-module-echo-cancel
        args = {
            library.name = aec/libspa-aec-webrtc
            monitor.mode = true
            audio.channels = 1
            audio.position = [ MONO ]
            node.latency = 2048/48000
            capture.props = { node.name = "dixie.aec.capture" node.description = "Dixie echo canceller input" }
            source.props = {
                node.name = "dixie.aec.source"
                node.description = "Dixie mic (echo cancelled)"
                priority.session = 0
                priority.driver = 0
            }
            aec.args = {
                webrtc.gain_control = false
                webrtc.extended_filter = true
                webrtc.noise_suppression = true
            }
        }
    }
]
"#;

pub struct Aec {
    child: Child,
    conf: PathBuf,
}

impl Drop for Aec {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.conf);
        tracing::info!("echo cancellation off");
    }
}

impl Aec {
    /// Start the canceller and wait until its source node exists.
    pub fn start() -> Result<Self> {
        if !cfg!(target_os = "linux") {
            bail!("echo cancellation needs PipeWire (Linux)");
        }
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let conf = dir.join(format!("dixie-aec-{}.conf", std::process::id()));
        std::fs::write(&conf, CONF).with_context(|| format!("write {}", conf.display()))?;

        let mut cmd = Command::new("pipewire");
        cmd.arg("-c").arg(&conf).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(target_os = "linux")]
        unsafe {
            use std::os::unix::process::CommandExt;
            // Die with us even on SIGKILL, so no orphan canceller keeps running.
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let child = cmd.spawn().context("spawn pipewire")?;
        let mut aec = Self { child, conf };

        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            if let Some(status) = aec.child.try_wait()? {
                bail!("pipewire exited ({status}); try `pipewire -c {}` by hand", aec.conf.display());
            }
            if crate::audio::node_id(SOURCE).is_some() {
                break;
            }
            if Instant::now() > deadline {
                bail!("node {SOURCE} did not appear");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        tracing::info!("echo cancellation on (WebRTC, monitor of the default sink)");
        Ok(aec)
    }
}
