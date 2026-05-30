use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    let url = "https://i.ytimg.com/vi/54Ld2597cVE/maxresdefault.jpg";
    let client = reqwest::Client::new();
    let response = client.get(url).send().await?;
    let bytes = response.bytes().await?;
    println!("Downloaded {} bytes", bytes.len());

    let img = image::load_from_memory(&bytes)?;
    println!("Image decoded successfully! Size: {}x{}", img.width(), img.height());

    Ok(())
}
