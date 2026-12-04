use hopvorn_lib::connection_manager::ConnectionController;
use hopvorn_lib::diagnostics::run_diagnostics;
use hopvorn_lib::server_discovery::summarize_countries;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("diagnostics");

    let ctrl = ConnectionController::new();
    ctrl.startup_recovery().await;

    match cmd {
        "diagnostics" => {
            let report = run_diagnostics(&ctrl).await;
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
        }
        "list-servers" => {
            let servers = ctrl.refresh_servers(true).await.expect("fetch servers");
            let countries = summarize_countries(&servers);
            println!(
                "Loaded {} servers across {} countries:",
                servers.len(),
                countries.len()
            );
            for c in &countries {
                println!(
                    "  {} ({}): {} servers, best={}ms",
                    c.country_name,
                    c.country_code,
                    c.server_count,
                    c.best_latency_ms
                        .map(|m| m.to_string())
                        .unwrap_or_else(|| "n/a".into())
                );
            }
            let reachable: Vec<_> = servers
                .iter()
                .filter(|s| s.tcp_latency_ms.is_some())
                .collect();
            println!("Reachable endpoints ({}):", reachable.len());
            for s in reachable.iter().take(12) {
                println!(
                    "  [{}] {}:{} ({}) {}ms | {:.1}Mbps | {} users",
                    s.country_code,
                    s.ip,
                    s.port,
                    s.proto,
                    s.tcp_latency_ms.unwrap_or(0),
                    s.speed_bps as f64 / 1_000_000.0,
                    s.num_sessions
                );
            }
        }
        "connect" => {
            let country = args.get(2).cloned();
            match ctrl.connect_auto(country).await {
                Ok(status) => {
                    println!("{}", serde_json::to_string_pretty(&status).unwrap());
                    let hold_secs: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
                    tokio::time::sleep(std::time::Duration::from_secs(hold_secs)).await;
                    let after = ctrl.disconnect().await.expect("disconnect");
                    println!(
                        "Disconnected:\n{}",
                        serde_json::to_string_pretty(&after).unwrap()
                    );
                }
                Err(e) => {
                    eprintln!("Connect failed: {e}");
                    let logs = ctrl.get_logs().await;
                    if !logs.is_empty() {
                        eprintln!("--- Recent Diagnostic Logs ---");
                        for line in logs.iter().rev().take(20).rev() {
                            eprintln!("{line}");
                        }
                    }
                    std::process::exit(1);
                }
            }
        }
        "cleanup" => {
            let status = ctrl.disconnect().await.expect("cleanup");
            println!("{}", serde_json::to_string_pretty(&status).unwrap());
        }
        other => {
            eprintln!("Unknown command '{other}'. Use: diagnostics | list-servers | connect [COUNTRY] [SECS] | cleanup");
            std::process::exit(2);
        }
    }
}
