#[tokio::test]
async fn live() {
    let dir = tempfile::tempdir().unwrap();
    for domain in ["digicert.com","ssl.com","globalsign.com","apple.com","example.com"] {
        let started = std::time::Instant::now();
        let first = super::logo(dir.path(), domain).await;
        let took = started.elapsed();
        let started = std::time::Instant::now();
        let again = super::logo(dir.path(), domain).await;
        println!("LIVE {domain}: {:?} in {took:?}, again {} in {:?}", first.as_ref().map(|l| l.as_ref().map(|s| s.len())), again.is_ok(), started.elapsed());
    }
    for entry in std::fs::read_dir(dir.path()).unwrap().flatten() {
        println!("LIVE file {:?} {}", entry.file_name(), entry.metadata().unwrap().len());
    }
    panic!("the output is above");
}
