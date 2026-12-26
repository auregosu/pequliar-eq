// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Makes one web page of the folder `manual`, for reading it offline. On
//! GitHub, the same folder is the wiki.

use std::{fs, io, path::Path};

use pulldown_cmark::{Event, Options, Parser, Tag, html};

/// What is around the text.
const TEMPLATE: &str = include_str!("manual.html");

/// The pages have the same order as in the menu, `_Sidebar.md`.
pub fn page(folder: &Path) -> io::Result<String> {
    let menu = fs::read_to_string(folder.join("_Sidebar.md"))?;
    let names = linked_pages(&menu);
    let mut chapters = String::new();
    for name in &names {
        let text = fs::read_to_string(folder.join(format!("{name}.md")))?;
        for linked in linked_pages(&text) {
            assert!(
                names.contains(&linked),
                "manual/{name}.md links to {linked}.md, which isn't in _Sidebar.md"
            );
        }
        // The wiki also shows the name of the file as the title.
        let title = name.replace('-', " ");
        let text = to_html(&text);
        chapters += &format!("<article id=\"{name}\">\n<h1>{title}</h1>\n{text}</article>\n");
    }
    Ok(TEMPLATE
        .replace("{version}", env!("CARGO_PKG_VERSION"))
        .replace("{menu}", &to_html(&menu))
        .replace("{chapters}", &chapters))
}

/// The names of the pages that a page links to.
fn linked_pages(text: &str) -> Vec<String> {
    parse(text)
        .filter_map(|event| match event {
            Event::Start(Tag::Link { dest_url, .. }) => Some(page_name(&dest_url)?.to_owned()),
            _ => None,
        })
        .collect()
}

/// "Bands" for a link to `Bands.md`, or `None` for one that leads somewhere else.
fn page_name(link: &str) -> Option<&str> {
    link.strip_suffix(".md").filter(|name| !name.contains('/'))
}

fn to_html(text: &str) -> String {
    let events = parse(text).map(|mut event| {
        // All pages are in the same file now.
        if let Event::Start(Tag::Link { dest_url, .. }) = &mut event
            && let Some(name) = page_name(dest_url)
        {
            *dest_url = format!("#{name}").into();
        }
        event
    });
    let mut result = String::new();
    html::push_html(&mut result, events);
    result
}

fn parse(text: &str) -> Parser<'_> {
    // Tables, and the colored boxes that GitHub calls alerts.
    Parser::new_ext(text, Options::ENABLE_TABLES | Options::ENABLE_GFM)
}
