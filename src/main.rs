#[tokio::main]
async fn main() -> anyhow::Result<()> {
    md2script::studio::cli::run_cli().await
}
