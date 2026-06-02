fn main() {
    let url = "https://youtu.be/54Ld2597cVE?si=KubGWhxbxaRM2GiH";
    let re = regex::Regex::new(
        r#"(?:youtube\.com/(?:[^/]+/.+/|(?:v|e(?:mbed)?|shorts|live)/|.*[?&]v=)|youtu\.be/)([a-zA-Z0-9_-]{11})"#,
    )
    .unwrap();
    if let Some(caps) = re.captures(url) {
        println!("Match: {}", &caps[1]);
    } else {
        println!("No match!");
    }
}
