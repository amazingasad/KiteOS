use kite_core::net::*;

const MA: Mac = [2, 0, 0, 0, 0, 1];
const MB: Mac = [2, 0, 0, 0, 0, 2];

struct Pair {
    a: NetStack,
    b: NetStack,
    t: u64,
    drop_every: u32,
    n: u32,
}
impl Pair {
    fn new() -> Pair {
        let mut a = NetStack::new(MA);
        let mut b = NetStack::new(MB);
        a.set_static([10, 0, 0, 2], [255, 255, 255, 0], [10, 0, 0, 1], [10, 0, 0, 1]);
        b.set_static([10, 0, 0, 1], [255, 255, 255, 0], [10, 0, 0, 1], [10, 0, 0, 1]);
        Pair { a, b, t: 1, drop_every: 0, n: 0 }
    }
    fn step(&mut self, ms: u64) {
        for _ in 0..ms {
            self.t += 1;
            self.a.tick(self.t);
            self.b.tick(self.t);
            for _ in 0..50 {
                let mut moved = false;
                while let Some(f) = self.a.next_frame() {
                    moved = true;
                    self.n += 1;
                    if self.drop_every == 0 || self.n % self.drop_every != 0 {
                        self.b.input(&f);
                    }
                }
                while let Some(f) = self.b.next_frame() {
                    moved = true;
                    self.n += 1;
                    if self.drop_every == 0 || self.n % self.drop_every != 0 {
                        self.a.input(&f);
                    }
                }
                if !moved {
                    break;
                }
            }
        }
    }
}

fn serve_once(p: &mut Pair, listener: usize, handler: &dyn Fn(&str) -> Vec<u8>) -> bool {
    if let Some(c) = p.b.tcp_accept(listener) {
        // wait for full request head
        let mut req = Vec::new();
        for _ in 0..200 {
            req.extend(p.b.tcp_recv(c));
            if req.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
            p.step(5);
        }
        let text = String::from_utf8_lossy(&req).to_string();
        let path = text.split(' ').nth(1).unwrap_or("/").to_string();
        let resp = handler(&path);
        p.b.tcp_send(c, &resp);
        p.b.tcp_close(c);
        return true;
    }
    false
}

#[test]
fn ping_and_arp() {
    let mut p = Pair::new();
    p.a.ping([10, 0, 0, 1], 7);
    p.step(50);
    assert!(p.a.ping_replies.iter().any(|r| r.0 == [10, 0, 0, 1] && r.1 == 7));
}

#[test]
fn tcp_echo_and_close() {
    let mut p = Pair::new();
    let l = p.b.tcp_listen(7000);
    let c = p.a.tcp_connect([10, 0, 0, 1], 7000);
    p.step(100);
    assert_eq!(p.a.tcp_state(c), TcpState::Established);
    let s = p.b.tcp_accept(l).expect("accepted");
    let payload: Vec<u8> = (0..20000u32).map(|i| (i % 251) as u8).collect();
    let mut sent = 0;
    let mut got = Vec::new();
    for _ in 0..2000 {
        if sent < payload.len() {
            sent += p.a.tcp_send(c, &payload[sent..]);
        }
        got.extend(p.b.tcp_recv(s));
        if got.len() == payload.len() {
            break;
        }
        p.step(2);
    }
    assert_eq!(got, payload);
    p.a.tcp_close(c);
    p.step(300);
    p.b.tcp_close(s);
    p.step(300);
    assert!(matches!(p.b.tcp_state(s), TcpState::Closed | TcpState::LastAck));
}

#[test]
fn tcp_survives_packet_loss() {
    let mut p = Pair::new();
    p.drop_every = 5;
    let l = p.b.tcp_listen(7001);
    let c = p.a.tcp_connect([10, 0, 0, 1], 7001);
    p.step(4000);
    assert_eq!(p.a.tcp_state(c), TcpState::Established);
    let s = p.b.tcp_accept(l).expect("accepted");
    let payload: Vec<u8> = (0..9000u32).map(|i| (i * 7 % 256) as u8).collect();
    p.a.tcp_send(c, &payload);
    let mut got = Vec::new();
    for _ in 0..30000 {
        got.extend(p.b.tcp_recv(s));
        if got.len() >= payload.len() {
            break;
        }
        p.step(1);
    }
    assert_eq!(got, payload);
}

#[test]
fn http_get_content_length_chunked_redirect() {
    let mut p = Pair::new();
    let l = p.b.tcp_listen(80);
    // content-length
    let id = p.a.http_begin("GET", "http://10.0.0.1/hello", vec![], vec![]);
    let mut result = None;
    for _ in 0..3000 {
        p.step(2);
        serve_once(&mut p, l, &|path| build_response(200, "text/plain", format!("hi {}", path).as_bytes()));
        for (i, r) in p.a.http_poll() {
            if i == id {
                result = Some(r);
            }
        }
        if result.is_some() {
            break;
        }
    }
    let r = result.expect("response").expect("ok");
    assert_eq!(r.status, 200);
    assert_eq!(String::from_utf8_lossy(&r.body), "hi /hello");

    // chunked + redirect
    let id = p.a.http_begin("GET", "http://10.0.0.1/old", vec![], vec![]);
    let mut result = None;
    for _ in 0..6000 {
        p.step(2);
        serve_once(&mut p, l, &|path| {
            if path == "/old" {
                b"HTTP/1.1 302 Found\r\nLocation: /new/page\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
            } else {
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nHello\r\n7\r\n, world\r\n0\r\n\r\n".to_vec()
            }
        });
        for (i, r) in p.a.http_poll() {
            if i == id {
                result = Some(r);
            }
        }
        if result.is_some() {
            break;
        }
    }
    let r = result.expect("response").expect("ok");
    assert_eq!(String::from_utf8_lossy(&r.body), "Hello, world");
    assert!(r.url.ends_with("/new/page"));
}

#[test]
fn dns_resolution() {
    let mut p = Pair::new();
    p.b.udp_bind(53);
    assert!(p.a.dns_lookup("example.test").is_none());
    let mut ok = false;
    for _ in 0..2000 {
        p.step(2);
        if let Some((src, sport, q)) = p.b.udp_recv(53) {
            // answer A 93.184.216.34
            let mut r = q.clone();
            r[2] = 0x81;
            r[3] = 0x80;
            r[6] = 0;
            r[7] = 1;
            r.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 93, 184, 216, 34]);
            p.b.udp_send(src, sport, 53, &r);
        }
        if let Some(ip) = p.a.dns_lookup("example.test") {
            assert_eq!(ip, [93, 184, 216, 34]);
            ok = true;
            break;
        }
    }
    assert!(ok);
}

#[test]
fn url_helpers() {
    assert_eq!(split_url("http://a.b:8080/x?y=1").unwrap(), ("a.b".to_string(), 8080, "/x?y=1".to_string()));
    assert_eq!(resolve_url("http://h/a/b/c.html", "../d.png"), "http://h/a/d.png");
    assert_eq!(resolve_url("http://h/a/b/c.html", "/z"), "http://h/z");
    assert_eq!(resolve_url("http://h/a/b/", "x?q=1"), "http://h/a/b/x?q=1");
    assert_eq!(parse_ip("192.168.1.20"), Some([192, 168, 1, 20]));
    assert_eq!(parse_ip("1.2.3"), None);
}
