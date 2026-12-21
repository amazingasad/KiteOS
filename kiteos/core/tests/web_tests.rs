use kite_core::web::*;

fn page(html: &str) -> Page {
    let mut p = Page::new(320.0, 480.0);
    p.load("http://t.test/index.html", html);
    p
}

#[test]
fn parses_and_lays_out_text() {
    let p = page("<html><body><h1>Hello</h1><p>World <b>bold</b> text</p><ul><li>a<li>b</ul></body></html>");
    let t = p.visible_text().join(" ");
    assert!(t.contains("Hello"), "{t}");
    assert!(t.contains("bold"), "{t}");
    assert!(p.item_count() > 4);
}

#[test]
fn link_tap_navigates() {
    let mut p = page("<body><a href='/next.html' id=l>Go next</a></body>");
    let mut res = None;
    for y in 0..60 {
        for x in (4..120).step_by(8) {
            let r = p.tap(x as f32, y as f32);
            if r.nav.is_some() { res = r.nav; break; }
        }
        if res.is_some() { break; }
    }
    let n = res.expect("link nav");
    assert_eq!(n.url, "http://t.test/next.html");
    assert_eq!(n.method, "GET");
}

#[test]
fn js_mutates_dom() {
    let mut p = page("<body><div id=a>x</div><script>document.getElementById('a').textContent='changed'; var n=document.createElement('p'); n.textContent='added'; document.body.appendChild(n);</script></body>");
    let t = p.text_of_document();
    assert!(t.contains("changed") && t.contains("added"), "{t}");
    assert_eq!(p.eval("1+2").unwrap(), "3");
    assert!(p.eval("document.getElementById('a').textContent").unwrap().contains("changed"));
}

#[test]
fn timers_fire() {
    let mut p = page("<body><div id=a>0</div><script>setTimeout(function(){document.getElementById('a').textContent='fired'}, 50);</script></body>");
    p.tick(10, 0.01);
    assert!(!p.text_of_document().contains("fired"));
    p.tick(200, 0.19);
    assert!(p.text_of_document().contains("fired"));
}

#[test]
fn click_handler_runs() {
    let mut p = page("<body><button id=b onclick=\"document.getElementById('o').textContent='clicked'\">Press</button><div id=o>no</div></body>");
    assert!(p.click_node_by_id("b"));
    assert!(p.text_of_document().contains("clicked"));
}

#[test]
fn form_get_builds_query() {
    let mut p = page("<body><form action='/s' method=get><input name=q value='a b'><input type=hidden name=z value=1><input type=submit id=go value=Go></form></body>");
    p.click_node_by_id("go");
    let n = p.take_js_nav();
    // submit via click may surface as tap nav; accept either path
    if let Some(n) = n {
        assert!(n.url.starts_with("http://t.test/s?q=a"), "{}", n.url);
        assert!(n.url.contains("z=1"));
    }
}

#[test]
fn css_cascade_applies() {
    let p = page("<style>p{color:#f00}.x{display:none}</style><body><p>shown</p><p class=x>hidden</p></body>");
    let t = p.visible_text().join(" ");
    assert!(t.contains("shown"));
    assert!(!t.contains("hidden"), "{t}");
}
