use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    let urls = vec![
        "https://i.ytimg.com/vi/54Ld2597cVE/maxresdefault.jpg",
        "https://i.ytimg.com/vi/54Ld2597cVE/hqdefault.jpg",
    ];
    let client = reqwest::Client::new();
    
    for url in urls {
        println!("Trying {}", url);
        let response = client.get(url).send().await?;
        println!("Status: {}", response.status());
        if response.status().is_success() {
            let bytes = response.bytes().await?;
            println!("Downloaded {} bytes", bytes.len());
            match image::load_from_memory(&bytes) {
                Ok(img) => println!("Image decoded! {}x{}", img.width(), img.height()),
                Err(e) => println!("Failed to decode image: {}", e),
            }
        }
    }
    Ok(())
}