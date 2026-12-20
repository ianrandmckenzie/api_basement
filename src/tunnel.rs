use std::collections::VecDeque;
use std::fmt;
use std::future::pending;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use tokio::process::Command as TokioCommand;
use tokio::sync::{oneshot, watch};
use tokio::time::sleep;

use crate::config::AppConfig;

#[derive(Clone, Debug)]
pub struct TunnelConfig {
    pub local_port: u16,
    pub proxy_domain: String,
    pub subdomain: String,
    pub reconnect_base_delay: Duration,
    pub reconnect_max_delay: Duration,
}

impl TunnelConfig {
    pub fn from_bind(
        bind: std::net::SocketAddr,
        proxy_domain: impl Into<String>,
        subdomain: impl Into<String>,
    ) -> Self {
        Self {
            local_port: bind.port(),
            proxy_domain: proxy_domain.into(),
            subdomain: subdomain.into(),
            reconnect_base_delay: Duration::from_millis(100),
            reconnect_max_delay: Duration::from_secs(5),
        }
    }

    pub fn external_url(&self) -> String {
        format!("https://{}.{}", self.subdomain, self.proxy_domain)
    }
}

#[derive(Clone, Debug)]
pub struct TunnelStatus {
    pub state: String,
    pub external_url: Option<String>,
    pub backend_label: String,
    pub details: String,
}

pub struct TunnelConnection {
    pub status: TunnelStatus,
    pub child: Option<tokio::process::Child>,
    pub drop_after: Option<Duration>,
}

impl TunnelConnection {
    pub fn stable(external_url: String, backend_label: String, details: String) -> Self {
        Self {
            status: TunnelStatus {
                state: "connected".to_string(),
                external_url: Some(external_url),
                backend_label,
                details,
            },
            child: None,
            drop_after: None,
        }
    }

    pub fn with_child(
        external_url: String,
        backend_label: String,
        details: String,
        child: tokio::process::Child,
    ) -> Self {
        Self {
            status: TunnelStatus {
                state: "connected".to_string(),
                external_url: Some(external_url),
                backend_label,
                details,
            },
            child: Some(child),
            drop_after: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum TunnelError {
    Transient(String),
}

impl fmt::Display for TunnelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TunnelError::Transient(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for TunnelError {}

fn local_lan_ipv4() -> Option<String> {
    use std::net::UdpSocket;

    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let address = socket.local_addr().ok()?.ip();
    if address.is_unspecified() {
        None
    } else {
        Some(address.to_string())
    }
}

#[async_trait]
pub trait TunnelBackend: Send + Sync + 'static {
    fn label(&self) -> String;

    async fn connect(
        &self,
        config: &TunnelConfig,
        attempt: u32,
    ) -> Result<TunnelConnection, TunnelError>;
}

#[derive(Clone, Default)]
pub struct MockTunnelBackend;

#[async_trait]
impl TunnelBackend for MockTunnelBackend {
    fn label(&self) -> String {
        "mock".to_string()
    }

    async fn connect(
        &self,
        config: &TunnelConfig,
        _attempt: u32,
    ) -> Result<TunnelConnection, TunnelError> {
        Ok(TunnelConnection::stable(
            format!("{}?local_port={}", config.external_url(), config.local_port),
            self.label(),
            "mock tunnel backend".to_string(),
        ))
    }
}

#[derive(Clone, Default)]
pub struct LanTunnelBackend;

#[async_trait]
impl TunnelBackend for LanTunnelBackend {
    fn label(&self) -> String {
        "lan".to_string()
    }

    async fn connect(
        &self,
        config: &TunnelConfig,
        _attempt: u32,
    ) -> Result<TunnelConnection, TunnelError> {
        let lan_ip = local_lan_ipv4().unwrap_or_else(|| "127.0.0.1".to_string());
        Ok(TunnelConnection::stable(
            format!("http://{lan_ip}:{}", config.local_port),
            self.label(),
            format!("LAN address: {lan_ip}:{}", config.local_port),
        ))
    }
}

#[derive(Clone)]
pub struct TailscaleTunnelBackend {
    hostname: Option<String>,
    command: String,
}

impl TailscaleTunnelBackend {
    pub fn new(hostname: Option<String>) -> Self {
        Self {
            hostname,
            command: "tailscale".to_string(),
        }
    }

    #[cfg(test)]
    fn with_command(hostname: Option<String>, command: impl Into<String>) -> Self {
        Self {
            hostname,
            command: command.into(),
        }
    }
}

#[async_trait]
impl TunnelBackend for TailscaleTunnelBackend {
    fn label(&self) -> String {
        "tailscale".to_string()
    }

    async fn connect(
        &self,
        config: &TunnelConfig,
        _attempt: u32,
    ) -> Result<TunnelConnection, TunnelError> {
        if let Some(hostname) = self
            .hostname
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            return Ok(TunnelConnection::stable(
                format!("http://{hostname}:{}", config.local_port),
                self.label(),
                format!("Tailscale hostname: {hostname}"),
            ));
        }

        match TokioCommand::new(&self.command)
            .args(["ip", "-4"])
            .stdin(Stdio::null())
            .output()
            .await
        {
            Ok(output) if output.status.success() => {
                let ip = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !ip.is_empty() {
                    return Ok(TunnelConnection::stable(
                        format!("http://{ip}:{}", config.local_port),
                        self.label(),
                        "Tailscale IPv4 address".to_string(),
                    ));
                }
            }
            Ok(output) => {
                return Err(TunnelError::Transient(format!(
                    "tailscale ip failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )));
            }
            Err(error) => {
                return Err(TunnelError::Transient(format!(
                    "failed to run {}: {error}",
                    self.command
                )));
            }
        }

        Err(TunnelError::Transient(
            "could not determine a Tailscale IPv4 address".to_string(),
        ))
    }
}

#[derive(Clone)]
pub struct CommandTunnelBackend {
    command: String,
    args: Vec<String>,
}

impl CommandTunnelBackend {
    pub fn new(command: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            command: command.into(),
            args,
        }
    }
}

#[async_trait]
impl TunnelBackend for CommandTunnelBackend {
    fn label(&self) -> String {
        self.command.clone()
    }

    async fn connect(
        &self,
        config: &TunnelConfig,
        attempt: u32,
    ) -> Result<TunnelConnection, TunnelError> {
        let mut command = TokioCommand::new(&self.command);
        let args = self
            .args
            .iter()
            .map(|arg| arg.replace("{CLOUD_SHELL_LOCAL_PORT}", &config.local_port.to_string()))
            .collect::<Vec<_>>();
        command
            .args(&args)
            .env("CLOUD_SHELL_LOCAL_PORT", config.local_port.to_string())
            .env("CLOUD_SHELL_EXTERNAL_URL", config.external_url())
            .env("CLOUD_SHELL_TUNNEL_ATTEMPT", attempt.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());

        let child = command.spawn().map_err(|error| {
            TunnelError::Transient(format!(
                "failed to launch tunnel command '{}': {error}",
                self.command
            ))
        })?;

        Ok(TunnelConnection::with_child(
            config.external_url(),
            self.label(),
            format!("command: {} {}", self.command, self.args.join(" ")),
            child,
        ))
    }
}

#[derive(Clone)]
pub enum TunnelBackendSelection {
    Mock(MockTunnelBackend),
    Lan(LanTunnelBackend),
    Tailscale(TailscaleTunnelBackend),
    Command(CommandTunnelBackend),
}

impl TunnelBackendSelection {
    pub fn from_config(config: &AppConfig) -> Self {
        let mode = config
            .tunnel
            .mode
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        match mode.as_str() {
            "tailscale" => Self::Tailscale(TailscaleTunnelBackend::new(
                config.tunnel.tailscale_hostname.clone(),
            )),
            "cloudflared" | "cloudflare" => {
                let mut args = config.tunnel.args.clone();
                if let Some(token) = config
                    .tunnel
                    .cloudflared_token
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    args = vec![
                        "tunnel".to_string(),
                        "--no-autoupdate".to_string(),
                        "run".to_string(),
                        "--token".to_string(),
                        token.to_string(),
                    ];
                } else if args.is_empty() {
                    args = vec![
                        "tunnel".to_string(),
                        "--url".to_string(),
                        "http://127.0.0.1:{CLOUD_SHELL_LOCAL_PORT}".to_string(),
                    ];
                }
                Self::Command(CommandTunnelBackend::new(
                    config
                        .tunnel
                        .command
                        .clone()
                        .unwrap_or_else(|| "cloudflared".to_string()),
                    args,
                ))
            }
            "lan" | "local" => Self::Lan(LanTunnelBackend),
            "mock" => Self::Mock(MockTunnelBackend),
            _ => match config.tunnel.command.clone() {
                Some(command) if !command.trim().is_empty() => Self::Command(
                    CommandTunnelBackend::new(command, config.tunnel.args.clone()),
                ),
                _ => Self::Lan(LanTunnelBackend),
            },
        }
    }
}

#[async_trait]
impl TunnelBackend for TunnelBackendSelection {
    fn label(&self) -> String {
        match self {
            TunnelBackendSelection::Mock(backend) => backend.label(),
            TunnelBackendSelection::Lan(backend) => backend.label(),
            TunnelBackendSelection::Tailscale(backend) => backend.label(),
            TunnelBackendSelection::Command(backend) => backend.label(),
        }
    }

    async fn connect(
        &self,
        config: &TunnelConfig,
        attempt: u32,
    ) -> Result<TunnelConnection, TunnelError> {
        match self {
            TunnelBackendSelection::Mock(backend) => backend.connect(config, attempt).await,
            TunnelBackendSelection::Lan(backend) => backend.connect(config, attempt).await,
            TunnelBackendSelection::Tailscale(backend) => backend.connect(config, attempt).await,
            TunnelBackendSelection::Command(backend) => backend.connect(config, attempt).await,
        }
    }
}

pub struct ScriptedTunnelBackend {
    sessions: Mutex<VecDeque<Result<TunnelConnection, TunnelError>>>,
}

impl ScriptedTunnelBackend {
    pub fn new(sessions: VecDeque<Result<TunnelConnection, TunnelError>>) -> Self {
        Self {
            sessions: Mutex::new(sessions),
        }
    }
}

#[async_trait]
impl TunnelBackend for ScriptedTunnelBackend {
    fn label(&self) -> String {
        "scripted".to_string()
    }

    async fn connect(
        &self,
        config: &TunnelConfig,
        _attempt: u32,
    ) -> Result<TunnelConnection, TunnelError> {
        let next = self
            .sessions
            .lock()
            .expect("scripted tunnel backend should lock")
            .pop_front();

        next.unwrap_or_else(|| {
            Ok(TunnelConnection::stable(
                format!("{}?local_port={}", config.external_url(), config.local_port),
                self.label(),
                "scripted tunnel backend".to_string(),
            ))
        })
    }
}

pub struct TunnelHandle {
    status_rx: watch::Receiver<Option<TunnelStatus>>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join_handle: tokio::task::JoinHandle<()>,
}

impl TunnelHandle {
    pub fn subscribe(&self) -> watch::Receiver<Option<TunnelStatus>> {
        self.status_rx.clone()
    }

    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }

        let _ = self.join_handle.await;
    }
}

pub fn spawn<B>(backend: B, config: TunnelConfig) -> TunnelHandle
where
    B: TunnelBackend,
{
    let (status_tx, status_rx) = watch::channel(None);
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();

    let join_handle = tokio::spawn(async move {
        let mut attempt = 0_u32;

        loop {
            let connection = match backend.connect(&config, attempt).await {
                Ok(session) => session,
                Err(error) => {
                    eprintln!("Reverse tunnel connect failed: {error}");
                    let _ = status_tx.send(Some(TunnelStatus {
                        state: "failed".to_string(),
                        external_url: None,
                        backend_label: backend.label(),
                        details: error.to_string(),
                    }));
                    attempt = attempt.saturating_add(1);
                    tokio::select! {
                        _ = sleep(backoff_delay(&config, attempt)) => {}
                        _ = &mut shutdown_rx => break,
                    }
                    continue;
                }
            };

            attempt = 0;

            let _ = status_tx.send(Some(connection.status.clone()));
            if let Some(url) = &connection.status.external_url {
                println!(
                    "Reverse tunnel ready at {} via {}",
                    url, connection.status.backend_label
                );
            }

            let drop_future = async move {
                if let Some(mut child) = connection.child {
                    let _ = child.wait().await;
                } else if let Some(delay) = connection.drop_after {
                    sleep(delay).await;
                } else {
                    pending::<()>().await;
                }
            };

            tokio::select! {
                _ = drop_future => {
                    eprintln!("Reverse tunnel dropped; reconnecting");
                    let _ = status_tx.send(Some(TunnelStatus {
                        state: "starting".to_string(),
                        external_url: None,
                        backend_label: backend.label(),
                        details: "reconnecting after drop".to_string(),
                    }));
                    attempt = attempt.saturating_add(1);
                    tokio::select! {
                        _ = sleep(backoff_delay(&config, attempt)) => {}
                        _ = &mut shutdown_rx => break,
                    }
                }
                _ = &mut shutdown_rx => break,
            }
        }
    });

    TunnelHandle {
        status_rx,
        shutdown_tx: Some(shutdown_tx),
        join_handle,
    }
}

fn backoff_delay(config: &TunnelConfig, attempt: u32) -> Duration {
    let exponent = attempt.min(10);
    let factor = 1_u32 << exponent;
    let millis = config
        .reconnect_base_delay
        .as_millis()
        .saturating_mul(factor as u128)
        .min(config.reconnect_max_delay.as_millis()) as u64;
    Duration::from_millis(millis.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppConfig, Branding, CustomEndpoint, TunnelSettings};

    #[test]
    fn tunnel_presets_select_expected_backends() {
        let make_config = |mode: &str| AppConfig {
            branding: Branding {
                name: "Test".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec![],
            storage_dir: None,
            custom_endpoints: vec![],
            cors_origins: vec![],
            app_packs: vec![],
            compatibility_routes: vec![],
            tunnel: TunnelSettings {
                mode: Some(mode.to_string()),
                tailscale_hostname: Some("device.tailnet.ts.net".to_string()),
                cloudflared_token: Some("test-token".to_string()),
                command: None,
                args: vec![],
                domain: None,
                subdomain: None,
            },
        };

        match TunnelBackendSelection::from_config(&make_config("lan")) {
            TunnelBackendSelection::Lan(_) => {}
            _ => panic!("LAN preset should select LAN backend"),
        }
        match TunnelBackendSelection::from_config(&make_config("tailscale")) {
            TunnelBackendSelection::Tailscale(_) => {}
            _ => panic!("Tailscale preset should select Tailscale backend"),
        }
        match TunnelBackendSelection::from_config(&make_config("cloudflared")) {
            TunnelBackendSelection::Command(_) => {}
            _ => panic!("Cloudflare preset should select command backend"),
        }
    }

    #[test]
    fn selects_command_backend_when_configured() {
        let config = AppConfig {
            branding: Branding {
                name: "api_basement".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec![],
            storage_dir: None,
            custom_endpoints: vec![CustomEndpoint {
                method: "GET".to_string(),
                path: "/api/v1/items".to_string(),
                sql_query: "SELECT 1;".to_string(),
            }],
            cors_origins: vec![],
            app_packs: vec![],
            compatibility_routes: vec![],
            tunnel: TunnelSettings {
                domain: Some("example.com".to_string()),
                subdomain: Some("demo".to_string()),
                command: Some("cloudflared".to_string()),
                args: vec![
                    "tunnel".to_string(),
                    "--url".to_string(),
                    "http://127.0.0.1:3000".to_string(),
                ],
                mode: None,
                tailscale_hostname: None,
                cloudflared_token: None,
            },
        };

        match TunnelBackendSelection::from_config(&config) {
            TunnelBackendSelection::Command(backend) => {
                assert_eq!(backend.label(), "cloudflared");
            }
            TunnelBackendSelection::Mock(_) => panic!("expected command-backed tunnel selection"),
            TunnelBackendSelection::Lan(_) => panic!("expected command-backed tunnel selection"),
            TunnelBackendSelection::Tailscale(_) => {
                panic!("expected command-backed tunnel selection")
            }
        }
    }

    #[tokio::test]
    async fn reconnects_after_scripted_drop_and_updates_url() {
        let mut sessions = VecDeque::new();
        sessions.push_back(Ok(TunnelConnection {
            status: TunnelStatus {
                state: "connected".to_string(),
                external_url: Some("https://alpha.cloud-shell.dev?local_port=3000".to_string()),
                backend_label: "scripted".to_string(),
                details: "first session".to_string(),
            },
            child: None,
            drop_after: Some(Duration::from_millis(20)),
        }));
        sessions.push_back(Ok(TunnelConnection::stable(
            "https://beta.cloud-shell.dev?local_port=3000".to_string(),
            "scripted".to_string(),
            "second session".to_string(),
        )));

        let handle = spawn(
            ScriptedTunnelBackend::new(sessions),
            TunnelConfig {
                local_port: 3000,
                proxy_domain: "cloud-shell.dev".to_string(),
                subdomain: "local".to_string(),
                reconnect_base_delay: Duration::from_millis(5),
                reconnect_max_delay: Duration::from_millis(20),
            },
        );

        let mut updates = handle.subscribe();

        updates
            .changed()
            .await
            .expect("first tunnel url should arrive");
        assert_eq!(
            updates
                .borrow()
                .as_ref()
                .and_then(|status| status.external_url.as_deref()),
            Some("https://alpha.cloud-shell.dev?local_port=3000")
        );

        updates
            .changed()
            .await
            .expect("disconnect should surface a starting state");
        assert_eq!(
            updates
                .borrow()
                .as_ref()
                .map(|status| status.state.as_str()),
            Some("starting")
        );

        updates
            .changed()
            .await
            .expect("reconnect should update the url");
        assert_eq!(
            updates
                .borrow()
                .as_ref()
                .and_then(|status| status.external_url.as_deref()),
            Some("https://beta.cloud-shell.dev?local_port=3000")
        );

        handle.shutdown().await;
    }

    #[tokio::test]
    async fn lan_and_hostname_backends_produce_expected_connections() {
        let config = TunnelConfig {
            local_port: 4321,
            proxy_domain: "example.com".to_string(),
            subdomain: "local".to_string(),
            reconnect_base_delay: Duration::from_millis(1),
            reconnect_max_delay: Duration::from_millis(5),
        };

        let lan = LanTunnelBackend
            .connect(&config, 0)
            .await
            .expect("LAN connection should succeed");
        assert_eq!(lan.status.backend_label, "lan");
        assert!(lan
            .status
            .external_url
            .as_deref()
            .expect("LAN URL should exist")
            .ends_with(":4321"));
        assert!(lan.status.details.starts_with("LAN address:"));

        let tailscale = TailscaleTunnelBackend::new(Some("device.example.ts.net".to_string()))
            .connect(&config, 0)
            .await
            .expect("configured Tailscale hostname should succeed");
        assert_eq!(
            tailscale.status.external_url.as_deref(),
            Some("http://device.example.ts.net:4321")
        );
        assert_eq!(
            tailscale.status.details,
            "Tailscale hostname: device.example.ts.net"
        );
    }

    #[test]
    fn cloudflared_selection_builds_token_or_url_arguments() {
        let make_config = |token: Option<&str>, args: Vec<&str>| AppConfig {
            branding: Branding {
                name: "Test".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: Vec::new(),
            storage_dir: None,
            custom_endpoints: Vec::new(),
            cors_origins: Vec::new(),
            app_packs: Vec::new(),
            compatibility_routes: Vec::new(),
            tunnel: TunnelSettings {
                mode: Some("cloudflared".to_string()),
                cloudflared_token: token.map(str::to_string),
                args: args.into_iter().map(str::to_string).collect(),
                ..Default::default()
            },
        };

        match TunnelBackendSelection::from_config(&make_config(Some("secret"), vec!["ignored"])) {
            TunnelBackendSelection::Command(backend) => {
                assert_eq!(
                    backend.args,
                    vec!["tunnel", "--no-autoupdate", "run", "--token", "secret"]
                );
            }
            _ => panic!("cloudflared should select command backend"),
        }
        match TunnelBackendSelection::from_config(&make_config(None, Vec::new())) {
            TunnelBackendSelection::Command(backend) => {
                assert_eq!(
                    backend.args,
                    vec![
                        "tunnel",
                        "--url",
                        "http://127.0.0.1:{CLOUD_SHELL_LOCAL_PORT}"
                    ]
                );
            }
            _ => panic!("cloudflared should select command backend"),
        }
    }

    #[tokio::test]
    async fn missing_tunnel_command_surfaces_failed_status_and_shuts_down() {
        let command =
            CommandTunnelBackend::new("definitely-missing-api-basement-command", Vec::new());
        let connection_error = command
            .connect(
                &TunnelConfig {
                    local_port: 3000,
                    proxy_domain: "example.com".to_string(),
                    subdomain: "local".to_string(),
                    reconnect_base_delay: Duration::from_millis(1),
                    reconnect_max_delay: Duration::from_millis(5),
                },
                0,
            )
            .await
            .err()
            .expect("missing command should fail");
        assert!(connection_error.to_string().contains("failed to launch"));

        let handle = spawn(
            ScriptedTunnelBackend::new(VecDeque::from([Err(TunnelError::Transient(
                "expected failure".to_string(),
            ))])),
            TunnelConfig {
                local_port: 3000,
                proxy_domain: "example.com".to_string(),
                subdomain: "local".to_string(),
                reconnect_base_delay: Duration::from_millis(50),
                reconnect_max_delay: Duration::from_millis(50),
            },
        );
        let mut updates = handle.subscribe();
        updates.changed().await.unwrap();
        assert_eq!(updates.borrow().as_ref().unwrap().state, "failed");
        assert_eq!(
            updates.borrow().as_ref().unwrap().details,
            "expected failure"
        );
        handle.shutdown().await;
    }

    #[test]
    fn backoff_delay_caps_attempt_growth() {
        let config = TunnelConfig {
            local_port: 3000,
            proxy_domain: "example.com".to_string(),
            subdomain: "local".to_string(),
            reconnect_base_delay: Duration::from_millis(10),
            reconnect_max_delay: Duration::from_millis(25),
        };

        assert_eq!(backoff_delay(&config, 0), Duration::from_millis(10));
        assert_eq!(backoff_delay(&config, 1), Duration::from_millis(20));
        assert_eq!(backoff_delay(&config, 2), Duration::from_millis(25));
        assert_eq!(backoff_delay(&config, 10), Duration::from_millis(25));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn tailscale_backend_uses_ipv4_output_and_reports_missing_executable() {
        use std::os::unix::fs::PermissionsExt;

        let tempdir = tempfile::tempdir().unwrap();
        let command_path = tempdir.path().join("mock-tailscale");
        std::fs::write(
            &command_path,
            "#!/bin/sh\n[ \"$1\" = \"ip\" ] && [ \"$2\" = \"-4\" ] || exit 2\nprintf '100.64.1.8\\n'\n",
        )
        .unwrap();
        let mut permissions = std::fs::metadata(&command_path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&command_path, permissions).unwrap();
        let config = TunnelConfig {
            local_port: 4321,
            proxy_domain: "example.com".to_string(),
            subdomain: "local".to_string(),
            reconnect_base_delay: Duration::from_millis(1),
            reconnect_max_delay: Duration::from_millis(5),
        };

        let connection =
            TailscaleTunnelBackend::with_command(None, command_path.to_string_lossy().to_string())
                .connect(&config, 0)
                .await
                .unwrap();
        assert_eq!(
            connection.status.external_url.as_deref(),
            Some("http://100.64.1.8:4321")
        );

        let error = TailscaleTunnelBackend::with_command(
            None,
            tempdir.path().join("missing-tailscale").to_string_lossy(),
        )
        .connect(&config, 0)
        .await
        .err()
        .expect("missing tailscale executable should fail");
        assert!(error.to_string().contains("failed to run"));
        assert!(error.to_string().contains("missing-tailscale"));
    }
}
