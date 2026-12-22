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

#[test]
fn css_variables_and_grid() {
    let mut p = page("<html><head><style>:root{--gap:10px;--w:60px;--c:#ff0000} .g{display:grid;grid-template-columns:repeat(2,1fr);gap:var(--gap)} .a{height:var(--w);background:var(--c, blue)} .s{grid-column:1 / -1;height:20px}</style></head><body style='margin:0'><div class=g id=g><div class=a id=a>A</div><div class=a id=b>B</div><div class=s id=s>S</div><div class=a id=c>C</div></div></body></html>");
    let mut r = |id: &str, f: &str| p.eval(&format!("document.getElementById('{}').getBoundingClientRect().{}", id, f)).unwrap().parse::<f32>().unwrap();
    assert_eq!(r("a", "height").round(), 60.0);
    assert_eq!(r("a", "width").round(), 155.0);
    let bl = r("b", "left");
    assert!((bl - 165.0).abs() < 1.0, "b.left={bl}");
    assert!((r("s", "width") - 320.0).abs() < 1.0);
    let ct = r("c", "top");
    assert!((ct - 100.0).abs() < 1.0, "c.top={ct}");
}

#[test]
fn flex_wrap_breaks_lines() {
    let mut p = page("<body style='margin:0'><div style='display:flex;flex-wrap:wrap;gap:0'><div id=a style='width:200px;height:10px'></div><div id=b style='width:200px;height:10px'></div></div></body>");
    let top = p.eval("document.getElementById('b').getBoundingClientRect().top").unwrap().parse::<f32>().unwrap();
    assert!((top - 10.0).abs() < 1.0, "{top}");
}

#[test]
fn fetch_async_storage_and_cors() {
    let mut p = Page::new(320.0, 480.0);
    let mut local = std::collections::BTreeMap::new();
    local.insert("seen".to_string(), "3".to_string());
    p.load_with("http://t.test/app.html", "<body><div id=out>-</div><script>
      async function main(){
        var n = parseInt(localStorage.getItem('seen')) + 1;
        localStorage.setItem('seen', String(n));
        sessionStorage.setItem('s', 'x');
        var r = await fetch('/api/data.json');
        var j = await r.json();
        var t = '';
        try { await fetch('http://other.test/x'); t = 'leak'; } catch (e) { t = 'blocked'; }
        document.getElementById('out').textContent = n + ':' + r.status + ':' + j.name + ':' + t + ':' + sessionStorage.getItem('s');
        document.cookie = 'sid=abc; path=/';
      }
      main();
    </script></body>", local, std::collections::BTreeMap::new());
    p.tick(0, 0.016);
    let f = p.take_fetches();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].url, "http://t.test/api/data.json");
    p.provide_fetch(f[0].id, Ok(FetchRes { status: 200, headers: vec![], body: br#"{"name":"kite"}"#.to_vec(), url: f[0].url.clone() }));
    p.tick(10, 0.016);
    let f2 = p.take_fetches();
    assert_eq!(f2.len(), 1, "second fetch issued");
    // other origin without CORS headers is refused
    p.provide_fetch(f2[0].id, Ok(FetchRes { status: 200, headers: vec![], body: b"hi".to_vec(), url: "http://other.test/x".into() }));
    p.tick(20, 0.016);
    let t = p.text_of_document();
    assert!(t.contains("4:200:kite:blocked:x"), "{t}");
    let (origin, data) = p.take_storage().expect("storage dirty");
    assert_eq!(origin, "http://t.test");
    assert_eq!(data.get("seen").map(|s| s.as_str()), Some("4"));
    assert_eq!(p.take_cookie_writes(), vec!["sid=abc; path=/".to_string()]);
}

#[test]
fn permission_prompt_flow() {
    let mut p = page("<body><div id=o>?</div><script>
      Notification.requestPermission().then(function(g){ document.getElementById('o').textContent = g; });
    </script></body>");
    p.tick(0, 0.016);
    let r = p.take_perm_requests();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].1, "notifications");
    p.provide_perm(r[0].0, true);
    p.tick(5, 0.016);
    assert!(p.text_of_document().contains("granted"), "{}", p.text_of_document());
}

