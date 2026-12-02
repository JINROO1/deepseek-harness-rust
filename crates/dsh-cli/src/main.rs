use dsh_agent::{Agent, AgentConfig};
use dsh_llm::DeepSeekClient;
use dsh_plugin_host::PluginHost;
use dsh_storage::SessionStore;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let plugins_dir = PathBuf::from("./plugins");
    let mut host = PluginHost::new(plugins_dir);
    let plugins = host.discover_and_load().await.unwrap_or_default();

    let api_key = std::env::var("DEEPSEEK_API_KEY").unwrap_or_default();
    let client = DeepSeekClient::new(api_key.clone());
    let mut agent = Agent::new(client, AgentConfig::default());
    let _store = SessionStore::open("dsh_sessions.db").ok();

    println!("DeepSeek Harness Rust CLI (escribe 'salir' para terminar)");
    println!("Plugins cargados: {}", plugins.len());
    for p in plugins {
        println!(" - {} ({}) [ui: {:?}]", p.name, p.id, p.ui_entry);
    }

    if api_key.is_empty() {
        println!("[Aviso] DEEPSEEK_API_KEY no configurada; modo solo local.");
        return;
    }

    let stdin = io::stdin();
    loop {
        print!("\n> ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let input = line.trim();
        if input.eq_ignore_ascii_case("salir") || input.eq_ignore_ascii_case("exit") {
            break;
        }
        if input.is_empty() {
            continue;
        }

        agent.push_user_message(input);
        match agent.step().await {
            Ok(reply) => println!("\n{reply}"),
            Err(e) => eprintln!("\n[Error] {e}"),
        }
    }
}
