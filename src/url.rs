pub fn validate_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL tidak boleh kosong.".to_string());
    }

    if trimmed.starts_with('-') {
        return Err("Format URL tidak valid.".to_string());
    }

    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("URL tidak boleh mengandung spasi atau karakter kontrol.".to_string());
    }

    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| "URL harus diawali dengan http:// atau https://.".to_string())?;

    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default();

    if host.is_empty()
        || !host.contains('.')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
    {
        return Err("Host pada URL tidak valid.".to_string());
    }

    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_http_and_https_urls_and_trims_whitespace() {
        let out = validate_url("  https://www.youtube.com/watch?v=dQw4w9WgXcQ \n").unwrap();
        assert_eq!(out, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");

        let short = validate_url("https://youtu.be/dQw4w9WgXcQ").unwrap();
        assert_eq!(short, "https://youtu.be/dQw4w9WgXcQ");

        let playlist = validate_url("https://www.youtube.com/playlist?list=PL123").unwrap();
        assert_eq!(playlist, "https://www.youtube.com/playlist?list=PL123");
    }

    #[test]
    fn rejects_empty_non_http_and_option_injection() {
        assert!(validate_url("").is_err());
        assert!(validate_url("   ").is_err());
        assert!(validate_url("--exec touch /tmp/pwn").is_err());
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("https://").is_err());
        assert!(validate_url("https://youtube.com/watch?v=abc def").is_err());
        assert!(validate_url("https://youtube.com/watch?v=a\n--exec").is_err());
        assert!(validate_url("https://localhost").is_err());
    }
}
