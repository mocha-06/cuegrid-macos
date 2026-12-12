#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    mac_deck::cli().await
}
