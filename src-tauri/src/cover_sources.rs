use std::collections::HashSet;

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use reqwest::{
    header::{ACCEPT, ACCEPT_LANGUAGE, REFERER, USER_AGENT},
    Client, Url,
};
use scraper::{Html, Selector};

use crate::models::CoverCandidate;

const SEVEN_K_SEARCH_RESULT_LIMIT: usize = 1;

fn client() -> Result<Client, String> {
    Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::limited(8))
        .build()
        .map_err(|error| format!("创建网络客户端失败：{error}"))
}

fn absolute_url(base: &str, value: &str) -> Option<String> {
    let base = Url::parse(base).ok()?;
    let joined = base.join(value).ok()?;
    matches!(joined.scheme(), "http" | "https").then(|| joined.to_string())
}

fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|character| {
            !character.is_whitespace()
                && !matches!(
                    character,
                    '-' | '_' | ':' | '：' | '·' | '（' | '）' | '(' | ')' | '[' | ']'
                )
        })
        .flat_map(char::to_lowercase)
        .collect()
}

fn relevance(query: &str, title: &str) -> i32 {
    let query = compact(query);
    let title = compact(title);
    if query.is_empty() || title.is_empty() {
        return 0;
    }
    if query == title {
        100
    } else if title.starts_with(&query) {
        80
    } else if title.contains(&query) {
        65
    } else if query.contains(&title) {
        50
    } else {
        0
    }
}

fn finalize(mut candidates: Vec<CoverCandidate>, query: &str) -> Vec<CoverCandidate> {
    candidates.sort_by(|left, right| {
        relevance(query, &right.title)
            .cmp(&relevance(query, &left.title))
    });
    let mut seen_pages = HashSet::new();
    let mut seen_images = HashSet::new();
    candidates
        .into_iter()
        .filter(|candidate| {
            seen_pages.insert(candidate.page_url.clone())
                && seen_images.insert(candidate.image_url.clone())
        })
        .take(18)
        .collect()
}

async fn search_4399(query: &str) -> Result<Vec<CoverCandidate>, String> {
    let url = Url::parse_with_params(
        "https://so2.4399.com/search/search.php",
        &[("k", query), ("sort", "rel"), ("view", "list")],
    )
    .map_err(|error| format!("构造 4399 搜索地址失败：{error}"))?;
    let response = client()?
        .get(url.clone())
        .header(USER_AGENT, "Mozilla/5.0 (Windows NT 10.0; Win64; x64) GameDeckTools/0.1")
        .header(ACCEPT, "text/html,application/xhtml+xml")
        .header(ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9")
        .send()
        .await
        .map_err(|error| format!("4399 搜索失败：{error}"))?
        .error_for_status()
        .map_err(|error| format!("4399 返回错误：{error}"))?;
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("读取 4399 搜索结果失败：{error}"))?;
    let (decoded, _, _) = encoding_rs::GBK.decode(&bytes);
    let document = Html::parse_document(&decoded);
    let item_selector = Selector::parse("div.type_d, div.spec").map_err(|error| error.to_string())?;
    let link_selector = Selector::parse("a.fl_img, a.spec_l").map_err(|error| error.to_string())?;
    let image_selector = Selector::parse("img").map_err(|error| error.to_string())?;
    let title_selector =
        Selector::parse("h2.sp_a a, h2.sp_a, img[title]").map_err(|error| error.to_string())?;
    let base = "https://so2.4399.com/";
    let mut candidates = Vec::new();
    for item in document.select(&item_selector) {
        let Some(link) = item.select(&link_selector).next() else {
            continue;
        };
        let Some(page_url) = link
            .value()
            .attr("href")
            .and_then(|href| absolute_url(base, href))
        else {
            continue;
        };
        let Some(image) = item.select(&image_selector).next() else {
            continue;
        };
        let Some(image_url) = image
            .value()
            .attr("src")
            .and_then(|src| absolute_url(base, src))
        else {
            continue;
        };
        let title = item
            .select(&title_selector)
            .find_map(|node| {
                let text = node.text().collect::<String>().trim().to_string();
                if !text.is_empty() {
                    Some(text)
                } else {
                    node.value().attr("title").map(str::trim).map(str::to_string)
                }
            })
            .or_else(|| image.value().attr("alt").map(str::trim).map(str::to_string));
        let Some(title) = title.filter(|title| !title.is_empty()) else {
            continue;
        };
        candidates.push(CoverCandidate {
            source: "4399".into(),
            title,
            page_url,
            image_url,
        });
    }
    Ok(finalize(candidates, query))
}

async fn search_7k7k(query: &str) -> Result<Vec<CoverCandidate>, String> {
    let encoded = urlencoding::encode(query);
    let url = format!("https://so.7k7k.com/game/{encoded}.htm");
    let response = client()?
        .get(&url)
        .header(USER_AGENT, "Mozilla/5.0 (Windows NT 10.0; Win64; x64) GameDeckTools/0.1")
        .header(ACCEPT, "text/html,application/xhtml+xml")
        .header(ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9")
        .send()
        .await
        .map_err(|error| format!("7k7k 搜索失败：{error}"))?
        .error_for_status()
        .map_err(|error| format!("7k7k 返回错误：{error}"))?;
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("读取 7k7k 搜索结果失败：{error}"))?;
    let (decoded, _, _) = encoding_rs::UTF_8.decode(&bytes);
    let document = Html::parse_document(&decoded);
    let base = "https://so.7k7k.com/";
    let mut candidates = Vec::new();
    let result_selector =
        Selector::parse(".about_list .about_item").map_err(|error| error.to_string())?;
    let result_link_selector =
        Selector::parse("a.about_i_tit").map_err(|error| error.to_string())?;
    let result_image_selector =
        Selector::parse(".about_i_left img").map_err(|error| error.to_string())?;
    let mut found_result_section = false;
    for item in document.select(&result_selector) {
        found_result_section = true;
        let Some(link) = item.select(&result_link_selector).next() else {
            continue;
        };
        let Some(page_url) = link
            .value()
            .attr("href")
            .and_then(|href| absolute_url(base, href))
        else {
            continue;
        };
        let Some(image) = item.select(&result_image_selector).next() else {
            continue;
        };
        let Some(image_url) = image
            .value()
            .attr("src")
            .and_then(|src| absolute_url(base, src))
        else {
            continue;
        };
        let title = Some(
            link.text()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        )
        .filter(|value| !value.is_empty())
        .or_else(|| image.value().attr("alt").map(str::trim).map(str::to_string));
        let Some(title) = title.filter(|title| !title.is_empty()) else {
            continue;
        };
        candidates.push(CoverCandidate {
            source: "7k7k".into(),
            title,
            page_url,
            image_url,
        });
    }
    if !found_result_section {
        let item_selector = Selector::parse("li.game_item").map_err(|error| error.to_string())?;
        let link_selector = Selector::parse("a[href]").map_err(|error| error.to_string())?;
        let image_selector = Selector::parse("img").map_err(|error| error.to_string())?;
        let title_selector = Selector::parse("p").map_err(|error| error.to_string())?;
        for item in document.select(&item_selector) {
            let Some(link) = item.select(&link_selector).next() else {
                continue;
            };
            let Some(page_url) = link
                .value()
                .attr("href")
                .and_then(|href| absolute_url(base, href))
            else {
                continue;
            };
            let Some(image) = item.select(&image_selector).next() else {
                continue;
            };
            let Some(image_url) = image
                .value()
                .attr("src")
                .and_then(|src| absolute_url(base, src))
            else {
                continue;
            };
            let title = item
                .select(&title_selector)
                .next()
                .map(|node| node.text().collect::<String>().trim().to_string())
                .or_else(|| image.value().attr("alt").map(str::trim).map(str::to_string));
            let Some(title) = title.filter(|title| !title.is_empty()) else {
                continue;
            };
            if relevance(query, &title) == 0 {
                continue;
            }
            candidates.push(CoverCandidate {
                source: "7k7k".into(),
                title,
                page_url,
                image_url,
            });
        }
    }
    let mut results = finalize(candidates, query);
    results.truncate(SEVEN_K_SEARCH_RESULT_LIMIT);
    Ok(results)
}

pub async fn search(query: &str) -> Result<Vec<CoverCandidate>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("请输入游戏名称。".into());
    }
    let (four, seven) = tokio::join!(search_4399(query), search_7k7k(query));
    let mut candidates = Vec::new();
    let mut errors = Vec::new();
    match four {
        Ok(items) => candidates.extend(items),
        Err(error) => errors.push(error),
    }
    match seven {
        Ok(items) => candidates.extend(items),
        Err(error) => errors.push(error),
    }
    if candidates.is_empty() && !errors.is_empty() {
        return Err(errors.join("；"));
    }
    Ok(candidates)
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1A\n") {
        Some("image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

pub async fn preview(image_url: &str, page_url: &str) -> Result<String, String> {
    let response = client()?
        .get(image_url)
        .header(USER_AGENT, "Mozilla/5.0 (Windows NT 10.0; Win64; x64) GameDeckTools/0.1")
        .header(REFERER, page_url)
        .send()
        .await
        .map_err(|error| format!("加载封面预览失败：{error}"))?
        .error_for_status()
        .map_err(|error| format!("封面预览地址返回错误：{error}"))?;
    if response.content_length().unwrap_or(0) > 15 * 1024 * 1024 {
        return Err("封面预览超过 15 MB 限制。".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("读取封面预览失败：{error}"))?;
    if bytes.len() > 15 * 1024 * 1024 {
        return Err("封面预览超过 15 MB 限制。".into());
    }
    let mime = image_mime(&bytes).ok_or("封面地址没有返回有效图片。")?;
    Ok(format!(
        "data:{mime};base64,{}",
        BASE64_STANDARD.encode(bytes)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_exact_title_before_variants() {
        assert!(relevance("植物大战僵尸", "植物大战僵尸") > relevance("植物大战僵尸", "植物大战僵尸2"));
        assert_eq!(compact(" 植 物：大战_僵尸 "), "植物大战僵尸");
    }

    #[test]
    fn resolves_protocol_relative_urls() {
        assert_eq!(
            absolute_url("https://so2.4399.com/", "//imga.4399.cn/demo.jpg").as_deref(),
            Some("https://imga.4399.cn/demo.jpg")
        );
    }

    #[test]
    fn recognizes_preview_image_types() {
        assert_eq!(image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(image_mime(b"\x89PNG\r\n\x1A\nrest"), Some("image/png"));
        assert_eq!(image_mime(b"<html>blocked</html>"), None);
    }

    #[tokio::test]
    #[ignore = "live network smoke test"]
    async fn live_search_returns_cover_candidates() {
        let results = search("森林冰火人").await.expect("live cover search");
        assert!(!results.is_empty());
        assert!(results.iter().any(|item| item.source == "4399"));
    }

    #[tokio::test]
    #[ignore = "live network smoke test"]
    async fn live_7k7k_uses_real_search_results() {
        let results = search_7k7k("无敌流浪汉7")
            .await
            .expect("live 7k7k search");
        assert_eq!(results.len(), 1);
        assert!(results
            .iter()
            .any(|item| item.title.contains("流浪汉")));
        assert!(results
            .iter()
            .all(|item| !matches!(item.title.as_str(), "神兵奇迹" | "三国杀：一将成名")));
        let preview = preview(&results[0].image_url, &results[0].page_url)
            .await
            .expect("live 7k7k cover preview");
        assert!(preview.starts_with("data:image/"));
    }
}
