//! KiteNet: a from-scratch TCP/IP stack — Ethernet II, ARP, IPv4, ICMP echo, UDP, DHCP client,
//! DNS resolver, TCP (handshake, retransmission, windowing, FIN handling, listen/accept) and an
//! HTTP/1.1 client (GET/POST, Content-Length, chunked, redirects). Plain HTTP only; HTTPS is
//! delegated to the host on the virtual backend (see Hal::host_http_begin).
use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

pub type Ip = [u8; 4];
pub type Mac = [u8; 6];

const BROADCAST: Mac = [0xFF; 6];
const MSS: usize = 1400;

fn csum(parts: &[&[u8]]) -> u16 {
    let mut sum = 0u32;
    let mut carry: Option<u8> = None;
    for p in parts {
        for &b in p.iter() {
            match carry.take() {
                Some(hi) => sum += ((hi as u32) << 8) | b as u32,
                None => carry = Some(b),
            }
        }
    }
    if let Some(hi) = carry {
        sum += (hi as u32) << 8;
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

fn rd16(d: &[u8], p: usize) -> u16 {
    ((d[p] as u16) << 8) | d[p + 1] as u16
}
fn rd32(d: &[u8], p: usize) -> u32 {
    ((d[p] as u32) << 24) | ((d[p + 1] as u32) << 16) | ((d[p + 2] as u32) << 8) | d[p + 3] as u32
}

pub fn parse_ip(s: &str) -> Option<Ip> {
    let mut out = [0u8; 4];
    let mut n = 0;
    for part in s.split('.') {
        if n >= 4 || part.is_empty() || part.len() > 3 {
            return None;
        }
        out[n] = part.parse::<u8>().ok()?;
        n += 1;
    }
    if n == 4 {
        Some(out)
    } else {
        None
    }
}
pub fn fmt_ip(ip: Ip) -> String {
    format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TcpState {
    Closed,
    Listen,
    SynSent,
    SynRcvd,
    Established,
    FinWait1,
    FinWait2,
    CloseWait,
    Closing,
    LastAck,
    TimeWait,
}

struct Seg {
    seq: u32,
    data: Vec<u8>,
    fin: bool,
    sent_at: u64,
    tries: u8,
}

pub struct Tcp {
    pub state: TcpState,
    pub local_port: u16,
    pub remote: Ip,
    pub remote_port: u16,
    snd_una: u32,
    snd_nxt: u32,
    rcv_nxt: u32,
    peer_wnd: u32,
    pub rx: VecDeque<u8>,
    tx_pending: VecDeque<u8>,
    inflight: Vec<Seg>,
    pub closed_by_peer: bool,
    pub reset: bool,
    want_close: bool,
    fin_sent: bool,
    time_wait_until: u64,
    pub accepted: VecDeque<usize>,
    parent: Option<usize>,
    syn_sent_at: u64,
    syn_tries: u8,
    ack_due: bool,
}

#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub url: String,
}
impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

#[derive(PartialEq)]
enum HStage {
    Resolve,
    Connect,
    Receive,
}
struct HttpJob {
    id: u32,
    url: String,
    host: String,
    port: u16,
    path: String,
    method: String,
    body: Vec<u8>,
    extra: Vec<(String, String)>,
    stage: HStage,
    sock: Option<usize>,
    buf: Vec<u8>,
    redirects: u8,
    started: u64,
}

#[derive(Clone, Debug)]
struct DnsPending {
    name: String,
    id: u16,
    sent_at: u64,
    tries: u8,
}

pub struct NetStack {
    pub mac: Mac,
    pub ip: Ip,
    pub mask: Ip,
    pub gw: Ip,
    pub dns: Ip,
    pub configured: bool,
    arp: BTreeMap<Ip, Mac>,
    arp_wait: Vec<(Ip, Vec<u8>, u64)>,
    out: VecDeque<Vec<u8>>,
    pub socks: Vec<Tcp>,
    udp: BTreeMap<u16, VecDeque<(Ip, u16, Vec<u8>)>>,
    ip_id: u16,
    now: u64,
    isn: u32,
    // dhcp
    dhcp_xid: u32,
    dhcp_state: u8, // 0 idle 1 discover 2 request 3 bound
    dhcp_at: u64,
    pub dhcp_server: Ip,
    // dns
    pub dns_cache: BTreeMap<String, Ip>,
    dns_pending: Vec<DnsPending>,
    dns_next: u16,
    // icmp
    pub ping_replies: Vec<(Ip, u16, u64)>,
    // http
    jobs: Vec<HttpJob>,
    done: Vec<(u32, Result<HttpResponse, String>)>,
    next_job: u32,
    pub stats_rx: u64,
    pub stats_tx: u64,
}

impl NetStack {
    pub fn new(mac: Mac) -> NetStack {
        NetStack {
            mac,
            ip: [0; 4],
            mask: [255, 255, 255, 0],
            gw: [0; 4],
            dns: [0; 4],
            configured: false,
            arp: BTreeMap::new(),
            arp_wait: Vec::new(),
            out: VecDeque::new(),
            socks: Vec::new(),
            udp: BTreeMap::new(),
            ip_id: 1,
            now: 0,
            isn: 0x1000_0000,
            dhcp_xid: 0x4B49_5445 ^ (mac[5] as u32),
            dhcp_state: 0,
            dhcp_at: 0,
            dhcp_server: [0; 4],
            dns_cache: BTreeMap::new(),
            dns_pending: Vec::new(),
            dns_next: 1,
            ping_replies: Vec::new(),
            jobs: Vec::new(),
            done: Vec::new(),
            next_job: 1,
            stats_rx: 0,
            stats_tx: 0,
        }
    }

    pub fn set_static(&mut self, ip: Ip, mask: Ip, gw: Ip, dns: Ip) {
        self.ip = ip;
        self.mask = mask;
        self.gw = gw;
        self.dns = dns;
        self.configured = true;
        self.dhcp_state = 3;
    }

    pub fn start_dhcp(&mut self) {
        self.dhcp_state = 1;
        self.dhcp_at = 0;
        self.configured = false;
    }

    pub fn next_frame(&mut self) -> Option<Vec<u8>> {
        let f = self.out.pop_front();
        if let Some(ref x) = f {
            self.stats_tx += x.len() as u64;
        }
        f
    }

    // ------------------------------------------------------------------ L2
    fn eth_send(&mut self, dst: Mac, ty: u16, payload: &[u8]) {
        let mut f = Vec::with_capacity(14 + payload.len());
        f.extend_from_slice(&dst);
        f.extend_from_slice(&self.mac);
        f.extend_from_slice(&ty.to_be_bytes());
        f.extend_from_slice(payload);
        if f.len() < 60 {
            f.resize(60, 0);
        }
        if self.out.len() < 512 {
            self.out.push_back(f);
        }
    }

    fn arp_request(&mut self, target: Ip) {
        let mut p = Vec::with_capacity(28);
        p.extend_from_slice(&[0, 1, 8, 0, 6, 4, 0, 1]);
        p.extend_from_slice(&self.mac);
        p.extend_from_slice(&self.ip);
        p.extend_from_slice(&[0; 6]);
        p.extend_from_slice(&target);
        self.eth_send(BROADCAST, 0x0806, &p);
    }

    fn next_hop(&self, dst: Ip) -> Ip {
        let same = (0..4).all(|i| dst[i] & self.mask[i] == self.ip[i] & self.mask[i]);
        if same || self.gw == [0; 4] {
            dst
        } else {
            self.gw
        }
    }

    fn ip_send(&mut self, dst: Ip, proto: u8, payload: &[u8]) {
        let mut h = Vec::with_capacity(20 + payload.len());
        h.push(0x45);
        h.push(0);
        h.extend_from_slice(&((20 + payload.len()) as u16).to_be_bytes());
        h.extend_from_slice(&self.ip_id.to_be_bytes());
        self.ip_id = self.ip_id.wrapping_add(1);
        h.extend_from_slice(&[0x40, 0]);
        h.push(64);
        h.push(proto);
        h.extend_from_slice(&[0, 0]);
        h.extend_from_slice(&self.ip);
        h.extend_from_slice(&dst);
        let c = csum(&[&h]);
        h[10] = (c >> 8) as u8;
        h[11] = c as u8;
        h.extend_from_slice(payload);
        if dst == [255; 4] {
            self.eth_send(BROADCAST, 0x0800, &h);
            return;
        }
        let hop = self.next_hop(dst);
        if let Some(m) = self.arp.get(&hop).copied() {
            self.eth_send(m, 0x0800, &h);
        } else {
            if self.arp_wait.len() < 64 {
                self.arp_wait.push((hop, h, self.now));
            }
            self.arp_request(hop);
        }
    }

    // ------------------------------------------------------------------ RX
    pub fn input(&mut self, f: &[u8]) {
        self.stats_rx += f.len() as u64;
        if f.len() < 14 {
            return;
        }
        let dst: Mac = [f[0], f[1], f[2], f[3], f[4], f[5]];
        if dst != self.mac && dst != BROADCAST {
            return;
        }
        let ty = rd16(f, 12);
        let p = &f[14..];
        match ty {
            0x0806 => self.on_arp(p),
            0x0800 => self.on_ip(p),
            _ => {}
        }
    }

    fn on_arp(&mut self, p: &[u8]) {
        if p.len() < 28 {
            return;
        }
        let op = rd16(p, 6);
        let smac: Mac = [p[8], p[9], p[10], p[11], p[12], p[13]];
        let sip: Ip = [p[14], p[15], p[16], p[17]];
        let tip: Ip = [p[24], p[25], p[26], p[27]];
        self.arp.insert(sip, smac);
        if op == 1 && tip == self.ip && self.configured {
            let mut r = Vec::with_capacity(28);
            r.extend_from_slice(&[0, 1, 8, 0, 6, 4, 0, 2]);
            r.extend_from_slice(&self.mac);
            r.extend_from_slice(&self.ip);
            r.extend_from_slice(&smac);
            r.extend_from_slice(&sip);
            self.eth_send(smac, 0x0806, &r);
        }
        // flush packets waiting on this hop
        let mut i = 0;
        while i < self.arp_wait.len() {
            if self.arp_wait[i].0 == sip {
                let (_, pkt, _) = self.arp_wait.remove(i);
                self.eth_send(smac, 0x0800, &pkt);
            } else {
                i += 1;
            }
        }
    }

    fn on_ip(&mut self, p: &[u8]) {
        if p.len() < 20 || p[0] >> 4 != 4 {
            return;
        }
        let ihl = ((p[0] & 15) as usize) * 4;
        let total = rd16(p, 2) as usize;
        if ihl < 20 || total > p.len() || total < ihl {
            return;
        }
        if rd16(p, 6) & 0x3FFF != 0 {
            return; // fragments unsupported
        }
        let proto = p[9];
        let src: Ip = [p[12], p[13], p[14], p[15]];
        let dst: Ip = [p[16], p[17], p[18], p[19]];
        if csum(&[&p[..ihl]]) != 0 {
            return;
        }
        let body = &p[ihl..total];
        if dst != self.ip && dst != [255; 4] && !(self.ip == [0; 4]) {
            return;
        }
        match proto {
            1 => self.on_icmp(src, body),
            6 => self.on_tcp(src, body),
            17 => self.on_udp(src, body),
            _ => {}
        }
    }

    fn on_icmp(&mut self, src: Ip, b: &[u8]) {
        if b.len() < 8 {
            return;
        }
        match b[0] {
            8 => {
                let mut r = b.to_vec();
                r[0] = 0;
                r[2] = 0;
                r[3] = 0;
                let c = csum(&[&r]);
                r[2] = (c >> 8) as u8;
                r[3] = c as u8;
                self.ip_send(src, 1, &r);
            }
            0 => {
                let seq = rd16(b, 6);
                self.ping_replies.push((src, seq, self.now));
            }
            _ => {}
        }
    }

    pub fn ping(&mut self, dst: Ip, seq: u16) {
        let mut m = vec![8u8, 0, 0, 0, 0x4B, 0x54, (seq >> 8) as u8, seq as u8];
        m.extend_from_slice(b"kiteos-ping-payload");
        let c = csum(&[&m]);
        m[2] = (c >> 8) as u8;
        m[3] = c as u8;
        self.ip_send(dst, 1, &m);
    }

    // ------------------------------------------------------------------ UDP
    pub fn udp_bind(&mut self, port: u16) {
        self.udp.entry(port).or_default();
    }
    pub fn udp_recv(&mut self, port: u16) -> Option<(Ip, u16, Vec<u8>)> {
        self.udp.get_mut(&port).and_then(|q| q.pop_front())
    }
    pub fn udp_send(&mut self, dst: Ip, dport: u16, sport: u16, data: &[u8]) {
        let mut u = Vec::with_capacity(8 + data.len());
        u.extend_from_slice(&sport.to_be_bytes());
        u.extend_from_slice(&dport.to_be_bytes());
        u.extend_from_slice(&((8 + data.len()) as u16).to_be_bytes());
        u.extend_from_slice(&[0, 0]);
        u.extend_from_slice(data);
        let mut ph = Vec::with_capacity(12);
        ph.extend_from_slice(&self.ip);
        ph.extend_from_slice(&dst);
        ph.extend_from_slice(&[0, 17]);
        ph.extend_from_slice(&(u.len() as u16).to_be_bytes());
        let mut c = csum(&[&ph, &u]);
        if c == 0 {
            c = 0xFFFF;
        }
        u[6] = (c >> 8) as u8;
        u[7] = c as u8;
        self.ip_send(dst, 17, &u);
    }
    fn on_udp(&mut self, src: Ip, b: &[u8]) {
        if b.len() < 8 {
            return;
        }
        let sport = rd16(b, 0);
        let dport = rd16(b, 2);
        let len = rd16(b, 4) as usize;
        if len < 8 || len > b.len() {
            return;
        }
        let data = &b[8..len];
        if sport == 67 && dport == 68 {
            self.on_dhcp(data);
            return;
        }
        if sport == 53 {
            self.on_dns(data);
            return;
        }
        if let Some(q) = self.udp.get_mut(&dport) {
            if q.len() < 64 {
                q.push_back((src, sport, data.to_vec()));
            }
        }
    }

    // ------------------------------------------------------------------ DHCP
    fn dhcp_send(&mut self, msg_type: u8, req_ip: Option<Ip>, server: Option<Ip>) {
        let mut p = vec![0u8; 236];
        p[0] = 1;
        p[1] = 1;
        p[2] = 6;
        p[4..8].copy_from_slice(&self.dhcp_xid.to_be_bytes());
        p[10] = 0x80; // broadcast flag
        p[28..34].copy_from_slice(&self.mac);
        p.extend_from_slice(&[99, 130, 83, 99]);
        p.extend_from_slice(&[53, 1, msg_type]);
        if let Some(r) = req_ip {
            p.extend_from_slice(&[50, 4]);
            p.extend_from_slice(&r);
        }
        if let Some(s) = server {
            p.extend_from_slice(&[54, 4]);
            p.extend_from_slice(&s);
        }
        p.extend_from_slice(&[55, 3, 1, 3, 6, 255]);
        // IP src 0.0.0.0 -> broadcast; build manually because self.ip may be unset
        let saved = self.ip;
        self.ip = [0; 4];
        self.udp_send([255; 4], 67, 68, &p);
        self.ip = saved;
    }

    fn on_dhcp(&mut self, d: &[u8]) {
        if d.len() < 240 || d[0] != 2 || rd32(d, 4) != self.dhcp_xid || d[236..240] != [99, 130, 83, 99] {
            return;
        }
        let yi: Ip = [d[16], d[17], d[18], d[19]];
        let mut mt = 0;
        let (mut mask, mut gw, mut dns, mut sid) = ([255, 255, 255, 0], [0; 4], [0; 4], [0; 4]);
        let mut i = 240;
        while i + 1 < d.len() {
            let o = d[i];
            if o == 255 {
                break;
            }
            if o == 0 {
                i += 1;
                continue;
            }
            let l = d[i + 1] as usize;
            if i + 2 + l > d.len() {
                break;
            }
            let v = &d[i + 2..i + 2 + l];
            match o {
                53 if l >= 1 => mt = v[0],
                1 if l >= 4 => mask = [v[0], v[1], v[2], v[3]],
                3 if l >= 4 => gw = [v[0], v[1], v[2], v[3]],
                6 if l >= 4 => dns = [v[0], v[1], v[2], v[3]],
                54 if l >= 4 => sid = [v[0], v[1], v[2], v[3]],
                _ => {}
            }
            i += 2 + l;
        }
        if mt == 2 && self.dhcp_state == 1 {
            self.dhcp_state = 2;
            self.dhcp_server = sid;
            self.dhcp_send(3, Some(yi), Some(sid));
        } else if mt == 5 && self.dhcp_state == 2 {
            self.ip = yi;
            self.mask = mask;
            self.gw = gw;
            self.dns = if dns == [0; 4] { gw } else { dns };
            self.configured = true;
            self.dhcp_state = 3;
        }
    }

    // ------------------------------------------------------------------ DNS
    /// Begin resolving; returns immediately with the IP if cached or literal.
    pub fn dns_lookup(&mut self, name: &str) -> Option<Ip> {
        if let Some(ip) = parse_ip(name) {
            return Some(ip);
        }
        let key = name.to_ascii_lowercase();
        if let Some(ip) = self.dns_cache.get(&key) {
            return Some(*ip);
        }
        if !self.dns_pending.iter().any(|p| p.name == key) {
            let id = self.dns_next;
            self.dns_next = self.dns_next.wrapping_add(1);
            self.dns_pending.push(DnsPending { name: key.clone(), id, sent_at: 0, tries: 0 });
        }
        None
    }

    fn dns_send(&mut self, name: &str, id: u16) {
        let mut q = Vec::new();
        q.extend_from_slice(&id.to_be_bytes());
        q.extend_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        for label in name.split('.') {
            q.push(label.len() as u8);
            q.extend_from_slice(label.as_bytes());
        }
        q.push(0);
        q.extend_from_slice(&[0, 1, 0, 1]);
        let dns = self.dns;
        self.udp_send(dns, 53, 5353, &q);
    }

    fn on_dns(&mut self, d: &[u8]) {
        if d.len() < 12 {
            return;
        }
        let id = rd16(d, 0);
        let Some(idx) = self.dns_pending.iter().position(|p| p.id == id) else { return };
        let name = self.dns_pending[idx].name.clone();
        let rcode = d[3] & 15;
        let qd = rd16(d, 4) as usize;
        let an = rd16(d, 6) as usize;
        let mut p = 12;
        let skip_name = |p: &mut usize| {
            while *p < d.len() {
                let l = d[*p] as usize;
                if l == 0 {
                    *p += 1;
                    return;
                }
                if l & 0xC0 == 0xC0 {
                    *p += 2;
                    return;
                }
                *p += l + 1;
            }
        };
        for _ in 0..qd {
            skip_name(&mut p);
            p += 4;
        }
        let mut found = None;
        for _ in 0..an {
            if p >= d.len() {
                break;
            }
            skip_name(&mut p);
            if p + 10 > d.len() {
                break;
            }
            let ty = rd16(d, p);
            let rdl = rd16(d, p + 8) as usize;
            p += 10;
            if ty == 1 && rdl == 4 && p + 4 <= d.len() {
                found = Some([d[p], d[p + 1], d[p + 2], d[p + 3]]);
                break;
            }
            p += rdl;
        }
        self.dns_pending.remove(idx);
        if let Some(ip) = found {
            self.dns_cache.insert(name, ip);
        } else if rcode != 0 || an == 0 {
            // negative: mark with 0.0.0.0 so jobs fail fast
            self.dns_cache.insert(name, [0; 4]);
        }
    }

    // ------------------------------------------------------------------ TCP
    fn new_sock(&mut self) -> usize {
        let t = Tcp {
            state: TcpState::Closed,
            local_port: 0,
            remote: [0; 4],
            remote_port: 0,
            snd_una: 0,
            snd_nxt: 0,
            rcv_nxt: 0,
            peer_wnd: 4096,
            rx: VecDeque::new(),
            tx_pending: VecDeque::new(),
            inflight: Vec::new(),
            closed_by_peer: false,
            reset: false,
            want_close: false,
            fin_sent: false,
            time_wait_until: 0,
            accepted: VecDeque::new(),
            parent: None,
            syn_sent_at: 0,
            syn_tries: 0,
            ack_due: false,
        };
        // reuse a dead slot
        for (i, s) in self.socks.iter_mut().enumerate() {
            if s.state == TcpState::Closed && s.parent.is_none() && s.rx.is_empty() && !s.reset && s.local_port == 0 {
                *s = t;
                return i;
            }
        }
        self.socks.push(t);
        self.socks.len() - 1
    }
    fn next_isn(&mut self) -> u32 {
        self.isn = self.isn.wrapping_add(64_000).wrapping_add((self.now as u32).wrapping_mul(251));
        self.isn
    }
    fn ephemeral(&mut self) -> u16 {
        let mut p = 49152 + ((self.now as u16).wrapping_mul(31).wrapping_add(self.socks.len() as u16 * 7)) % 16000;
        while self.socks.iter().any(|s| s.local_port == p && s.state != TcpState::Closed) {
            p += 1;
        }
        p
    }

    pub fn tcp_connect(&mut self, ip: Ip, port: u16) -> usize {
        let id = self.new_sock();
        let lp = self.ephemeral();
        let isn = self.next_isn();
        let now = self.now;
        let s = &mut self.socks[id];
        s.local_port = lp;
        s.remote = ip;
        s.remote_port = port;
        s.snd_una = isn;
        s.snd_nxt = isn.wrapping_add(1);
        s.state = TcpState::SynSent;
        s.syn_sent_at = now;
        s.syn_tries = 1;
        self.tcp_emit(id, 0x02, &[], isn);
        id
    }
    pub fn tcp_listen(&mut self, port: u16) -> usize {
        let id = self.new_sock();
        let s = &mut self.socks[id];
        s.local_port = port;
        s.state = TcpState::Listen;
        id
    }
    pub fn tcp_accept(&mut self, listener: usize) -> Option<usize> {
        self.socks.get_mut(listener).and_then(|s| s.accepted.pop_front())
    }
    pub fn tcp_send(&mut self, id: usize, data: &[u8]) -> usize {
        let s = &mut self.socks[id];
        if !matches!(s.state, TcpState::Established | TcpState::CloseWait | TcpState::SynSent | TcpState::SynRcvd) || s.want_close {
            return 0;
        }
        let room = 64 * 1024usize.saturating_sub(s.tx_pending.len());
        let n = data.len().min(room.max(0));
        s.tx_pending.extend(data[..n].iter().copied());
        n
    }
    pub fn tcp_recv(&mut self, id: usize) -> Vec<u8> {
        let s = &mut self.socks[id];
        s.rx.drain(..).collect()
    }
    pub fn tcp_close(&mut self, id: usize) {
        let s = &mut self.socks[id];
        match s.state {
            TcpState::Listen | TcpState::SynSent | TcpState::Closed => {
                s.state = TcpState::Closed;
                s.local_port = 0;
            }
            _ => s.want_close = true,
        }
    }
    pub fn tcp_release(&mut self, id: usize) {
        let s = &mut self.socks[id];
        s.rx.clear();
        s.tx_pending.clear();
        s.inflight.clear();
        s.state = TcpState::Closed;
        s.local_port = 0;
        s.reset = false;
        s.parent = None;
    }
    pub fn tcp_state(&self, id: usize) -> TcpState {
        self.socks[id].state
    }

    fn tcp_emit(&mut self, id: usize, flags: u8, data: &[u8], seq: u32) {
        let (lp, rp, rip, ack, wnd) = {
            let s = &self.socks[id];
            let wnd = (16384usize.saturating_sub(s.rx.len())).min(65535) as u16;
            (s.local_port, s.remote_port, s.remote, s.rcv_nxt, wnd)
        };
        let mut t = Vec::with_capacity(20 + data.len() + 4);
        t.extend_from_slice(&lp.to_be_bytes());
        t.extend_from_slice(&rp.to_be_bytes());
        t.extend_from_slice(&seq.to_be_bytes());
        t.extend_from_slice(&(if flags & 0x10 != 0 { ack } else { 0 }).to_be_bytes());
        let syn = flags & 0x02 != 0;
        t.push(if syn { 0x60 } else { 0x50 });
        t.push(flags);
        t.extend_from_slice(&wnd.to_be_bytes());
        t.extend_from_slice(&[0, 0, 0, 0]);
        if syn {
            t.extend_from_slice(&[2, 4, (MSS >> 8) as u8, MSS as u8]);
        }
        t.extend_from_slice(data);
        let mut ph = Vec::with_capacity(12);
        ph.extend_from_slice(&self.ip);
        ph.extend_from_slice(&rip);
        ph.extend_from_slice(&[0, 6]);
        ph.extend_from_slice(&(t.len() as u16).to_be_bytes());
        let c = csum(&[&ph, &t]);
        t[16] = (c >> 8) as u8;
        t[17] = c as u8;
        self.ip_send(rip, 6, &t);
    }

    fn rst_reply(&mut self, src: Ip, sport: u16, dport: u16, seq: u32, ack: u32, had_ack: bool, seg_len: u32) {
        let mut t = Vec::with_capacity(20);
        t.extend_from_slice(&dport.to_be_bytes());
        t.extend_from_slice(&sport.to_be_bytes());
        let (s, a, fl) = if had_ack { (ack, 0, 0x04u8) } else { (0, seq.wrapping_add(seg_len), 0x14u8) };
        t.extend_from_slice(&s.to_be_bytes());
        t.extend_from_slice(&a.to_be_bytes());
        t.push(0x50);
        t.push(fl);
        t.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let mut ph = Vec::new();
        ph.extend_from_slice(&self.ip);
        ph.extend_from_slice(&src);
        ph.extend_from_slice(&[0, 6]);
        ph.extend_from_slice(&(t.len() as u16).to_be_bytes());
        let c = csum(&[&ph, &t]);
        t[16] = (c >> 8) as u8;
        t[17] = c as u8;
        self.ip_send(src, 6, &t);
    }

    fn on_tcp(&mut self, src: Ip, b: &[u8]) {
        if b.len() < 20 {
            return;
        }
        let mut ph = Vec::with_capacity(12);
        ph.extend_from_slice(&src);
        ph.extend_from_slice(&self.ip);
        ph.extend_from_slice(&[0, 6]);
        ph.extend_from_slice(&(b.len() as u16).to_be_bytes());
        if csum(&[&ph, b]) != 0 {
            return;
        }
        let sport = rd16(b, 0);
        let dport = rd16(b, 2);
        let seq = rd32(b, 4);
        let ack = rd32(b, 8);
        let off = ((b[12] >> 4) as usize) * 4;
        let flags = b[13];
        let wnd = rd16(b, 14) as u32;
        if off < 20 || off > b.len() {
            return;
        }
        let data = &b[off..];
        let (syn, ackf, fin, rst) = (flags & 2 != 0, flags & 0x10 != 0, flags & 1 != 0, flags & 4 != 0);
        let seg_len = data.len() as u32 + syn as u32 + fin as u32;
        // find established-ish match
        let mut m = self.socks.iter().position(|s| s.state != TcpState::Closed && s.state != TcpState::Listen && s.local_port == dport && s.remote == src && s.remote_port == sport);
        if m.is_none() {
            // listener?
            if syn && !ackf {
                if let Some(l) = self.socks.iter().position(|s| s.state == TcpState::Listen && s.local_port == dport) {
                    let id = self.new_sock();
                    let isn = self.next_isn();
                    let s = &mut self.socks[id];
                    s.local_port = dport;
                    s.remote = src;
                    s.remote_port = sport;
                    s.rcv_nxt = seq.wrapping_add(1);
                    s.snd_una = isn;
                    s.snd_nxt = isn.wrapping_add(1);
                    s.peer_wnd = wnd;
                    s.state = TcpState::SynRcvd;
                    s.syn_sent_at = self.now;
                    s.syn_tries = 1;
                    s.parent = Some(l);
                    self.tcp_emit(id, 0x12, &[], isn);
                    return;
                }
            }
            if !rst {
                self.rst_reply(src, sport, dport, seq, ack, ackf, seg_len);
            }
            return;
        }
        let id = m.take().unwrap();
        let now = self.now;
        if rst {
            let s = &mut self.socks[id];
            s.reset = true;
            s.state = TcpState::Closed;
            return;
        }
        let state = self.socks[id].state;
        match state {
            TcpState::SynSent => {
                if syn && ackf && ack == self.socks[id].snd_nxt {
                    let s = &mut self.socks[id];
                    s.rcv_nxt = seq.wrapping_add(1);
                    s.snd_una = ack;
                    s.peer_wnd = wnd;
                    s.state = TcpState::Established;
                    let sn = s.snd_nxt;
                    self.tcp_emit(id, 0x10, &[], sn);
                }
                return;
            }
            TcpState::SynRcvd => {
                if ackf && ack == self.socks[id].snd_nxt {
                    let s = &mut self.socks[id];
                    s.snd_una = ack;
                    s.peer_wnd = wnd;
                    s.state = TcpState::Established;
                    if let Some(p) = s.parent {
                        self.socks[p].accepted.push_back(id);
                    }
                } else {
                    return;
                }
            }
            _ => {}
        }
        // ACK processing
        if ackf {
            let s = &mut self.socks[id];
            let acked = ack.wrapping_sub(s.snd_una);
            if acked > 0 && acked <= s.snd_nxt.wrapping_sub(s.snd_una) {
                s.snd_una = ack;
                s.inflight.retain(|g| {
                    let end = g.seq.wrapping_add(g.data.len() as u32).wrapping_add(g.fin as u32);
                    (end.wrapping_sub(ack) as i32) > 0
                });
            }
            s.peer_wnd = wnd;
            if s.fin_sent && s.snd_una == s.snd_nxt {
                match s.state {
                    TcpState::FinWait1 => s.state = TcpState::FinWait2,
                    TcpState::Closing => {
                        s.state = TcpState::TimeWait;
                        s.time_wait_until = now + 2000;
                    }
                    TcpState::LastAck => {
                        s.state = TcpState::Closed;
                        s.local_port = 0;
                        return;
                    }
                    _ => {}
                }
            }
        }
        // data
        let s = &mut self.socks[id];
        if seq == s.rcv_nxt {
            if !data.is_empty() && matches!(s.state, TcpState::Established | TcpState::FinWait1 | TcpState::FinWait2) {
                if s.rx.len() + data.len() <= 4 * 1024 * 1024 {
                    s.rx.extend(data.iter().copied());
                    s.rcv_nxt = s.rcv_nxt.wrapping_add(data.len() as u32);
                }
                s.ack_due = true;
            }
            if fin {
                s.rcv_nxt = s.rcv_nxt.wrapping_add(1);
                s.closed_by_peer = true;
                s.ack_due = true;
                match s.state {
                    TcpState::Established => s.state = TcpState::CloseWait,
                    TcpState::FinWait1 => s.state = TcpState::Closing,
                    TcpState::FinWait2 => {
                        s.state = TcpState::TimeWait;
                        s.time_wait_until = now + 2000;
                    }
                    _ => {}
                }
            }
        } else if seg_len > 0 {
            s.ack_due = true; // duplicate / out of order: re-ACK
        }
    }

    fn tcp_service(&mut self) {
        let now = self.now;
        for id in 0..self.socks.len() {
            let st = self.socks[id].state;
            if st == TcpState::Closed || st == TcpState::Listen {
                continue;
            }
            if st == TcpState::SynSent {
                let (at, tries) = (self.socks[id].syn_sent_at, self.socks[id].syn_tries);
                if now.saturating_sub(at) > 800u64 << tries.min(4) {
                    if tries >= 5 {
                        let s = &mut self.socks[id];
                        s.reset = true;
                        s.state = TcpState::Closed;
                    } else {
                        let seq = self.socks[id].snd_una;
                        let s = &mut self.socks[id];
                        s.syn_tries += 1;
                        s.syn_sent_at = now;
                        self.tcp_emit(id, 0x02, &[], seq);
                    }
                }
                continue;
            }
            if st == TcpState::SynRcvd {
                let (at, tries) = (self.socks[id].syn_sent_at, self.socks[id].syn_tries);
                if now.saturating_sub(at) > 800u64 << tries.min(4) {
                    if tries >= 5 {
                        let s = &mut self.socks[id];
                        s.state = TcpState::Closed;
                        s.local_port = 0;
                    } else {
                        let seq = self.socks[id].snd_una;
                        let s = &mut self.socks[id];
                        s.syn_tries += 1;
                        s.syn_sent_at = now;
                        self.tcp_emit(id, 0x12, &[], seq);
                    }
                }
                continue;
            }
            if st == TcpState::TimeWait {
                if now >= self.socks[id].time_wait_until {
                    let s = &mut self.socks[id];
                    s.state = TcpState::Closed;
                    s.local_port = 0;
                }
                continue;
            }
            // retransmissions
            let mut resend: Vec<(u32, Vec<u8>, bool)> = Vec::new();
            let mut dead = false;
            {
                let s = &mut self.socks[id];
                for g in s.inflight.iter_mut() {
                    let rto = 600u64 << g.tries.min(4);
                    if now.saturating_sub(g.sent_at) > rto {
                        if g.tries >= 7 {
                            dead = true;
                            break;
                        }
                        g.tries += 1;
                        g.sent_at = now;
                        resend.push((g.seq, g.data.clone(), g.fin));
                    }
                }
                if dead {
                    s.reset = true;
                    s.state = TcpState::Closed;
                    s.local_port = 0;
                }
            }
            if dead {
                continue;
            }
            for (seq, d, f) in resend {
                self.tcp_emit(id, 0x10 | if f { 1 } else { 0 } | if d.is_empty() { 0 } else { 8 }, &d, seq);
            }
            // new data
            loop {
                let (can, seq, chunk) = {
                    let s = &mut self.socks[id];
                    if !matches!(s.state, TcpState::Established | TcpState::CloseWait) || s.tx_pending.is_empty() {
                        (false, 0, Vec::new())
                    } else {
                        let inflight_bytes = s.snd_nxt.wrapping_sub(s.snd_una);
                        let win = s.peer_wnd.min(8 * MSS as u32);
                        if inflight_bytes >= win {
                            (false, 0, Vec::new())
                        } else {
                            let n = s.tx_pending.len().min(MSS).min((win - inflight_bytes) as usize);
                            let chunk: Vec<u8> = s.tx_pending.drain(..n).collect();
                            let seq = s.snd_nxt;
                            s.snd_nxt = s.snd_nxt.wrapping_add(n as u32);
                            s.inflight.push(Seg { seq, data: chunk.clone(), fin: false, sent_at: now, tries: 0 });
                            (true, seq, chunk)
                        }
                    }
                };
                if !can {
                    break;
                }
                self.tcp_emit(id, 0x18, &chunk, seq);
                self.socks[id].ack_due = false;
            }
            // FIN
            let need_fin = {
                let s = &self.socks[id];
                s.want_close && !s.fin_sent && s.tx_pending.is_empty() && matches!(s.state, TcpState::Established | TcpState::CloseWait)
            };
            if need_fin {
                let seq = self.socks[id].snd_nxt;
                {
                    let s = &mut self.socks[id];
                    s.snd_nxt = s.snd_nxt.wrapping_add(1);
                    s.fin_sent = true;
                    s.inflight.push(Seg { seq, data: Vec::new(), fin: true, sent_at: now, tries: 0 });
                    s.state = if s.state == TcpState::CloseWait { TcpState::LastAck } else { TcpState::FinWait1 };
                }
                self.tcp_emit(id, 0x11, &[], seq);
                self.socks[id].ack_due = false;
            }
            if self.socks[id].ack_due {
                let seq = self.socks[id].snd_nxt;
                self.socks[id].ack_due = false;
                self.tcp_emit(id, 0x10, &[], seq);
            }
        }
    }

    // ------------------------------------------------------------------ HTTP
    pub fn http_begin(&mut self, method: &str, url: &str, headers: Vec<(String, String)>, body: Vec<u8>) -> u32 {
        let id = self.next_job;
        self.next_job += 1;
        match split_url(url) {
            Ok((host, port, path)) => {
                self.jobs.push(HttpJob {
                    id,
                    url: url.to_string(),
                    host,
                    port,
                    path,
                    method: method.to_string(),
                    body,
                    extra: headers,
                    stage: HStage::Resolve,
                    sock: None,
                    buf: Vec::new(),
                    redirects: 0,
                    started: self.now,
                });
            }
            Err(e) => self.done.push((id, Err(e))),
        }
        id
    }
    pub fn http_poll(&mut self) -> Vec<(u32, Result<HttpResponse, String>)> {
        core::mem::take(&mut self.done)
    }
    pub fn http_pending(&self) -> usize {
        self.jobs.len()
    }

    fn http_service(&mut self) {
        let now = self.now;
        let mut i = 0;
        while i < self.jobs.len() {
            let mut finished: Option<Result<HttpResponse, String>> = None;
            let stage_is = |j: &HttpJob| match j.stage {
                HStage::Resolve => 0,
                HStage::Connect => 1,
                HStage::Receive => 2,
            };
            if now.saturating_sub(self.jobs[i].started) > 30_000 {
                finished = Some(Err("timed out".to_string()));
            } else if !self.configured {
                // wait for DHCP
            } else {
                match stage_is(&self.jobs[i]) {
                    0 => {
                        let host = self.jobs[i].host.clone();
                        match self.dns_lookup(&host) {
                            Some(ip) if ip == [0; 4] => finished = Some(Err(format!("cannot resolve {}", host))),
                            Some(ip) => {
                                let port = self.jobs[i].port;
                                let s = self.tcp_connect(ip, port);
                                self.jobs[i].sock = Some(s);
                                self.jobs[i].stage = HStage::Connect;
                            }
                            None => {}
                        }
                    }
                    1 => {
                        let sid = self.jobs[i].sock.unwrap();
                        if self.socks[sid].reset {
                            finished = Some(Err("connection refused".to_string()));
                        } else if self.socks[sid].state == TcpState::Established {
                            let j = &self.jobs[i];
                            let mut req = format!("{} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: KiteOS/1.0\r\nAccept: */*\r\nConnection: close\r\n", j.method, j.path, j.host);
                            for (k, v) in &j.extra {
                                req.push_str(&format!("{}: {}\r\n", k, v));
                            }
                            if !j.body.is_empty() || j.method == "POST" {
                                req.push_str(&format!("Content-Length: {}\r\n", j.body.len()));
                            }
                            req.push_str("\r\n");
                            let mut bytes = req.into_bytes();
                            bytes.extend_from_slice(&j.body);
                            self.tcp_send(sid, &bytes);
                            self.jobs[i].stage = HStage::Receive;
                        }
                    }
                    _ => {
                        let sid = self.jobs[i].sock.unwrap();
                        let chunk = self.tcp_recv(sid);
                        self.jobs[i].buf.extend_from_slice(&chunk);
                        let closed = self.socks[sid].closed_by_peer || self.socks[sid].reset || self.socks[sid].state == TcpState::Closed;
                        match parse_response(&self.jobs[i].buf, closed) {
                            Ok(Some(mut resp)) => {
                                resp.url = self.jobs[i].url.clone();
                                self.tcp_close(sid);
                                let redirect = matches!(resp.status, 301 | 302 | 303 | 307 | 308) && self.jobs[i].redirects < 5;
                                if redirect {
                                    if let Some(loc) = resp.header("location").map(|s| s.to_string()) {
                                        let newurl = resolve_url(&self.jobs[i].url, &loc);
                                        match split_url(&newurl) {
                                            Ok((h, p, path)) => {
                                                let j = &mut self.jobs[i];
                                                j.url = newurl;
                                                j.host = h;
                                                j.port = p;
                                                j.path = path;
                                                j.redirects += 1;
                                                j.stage = HStage::Resolve;
                                                j.buf.clear();
                                                j.sock = None;
                                                if resp.status == 303 || resp.status == 301 || resp.status == 302 {
                                                    j.method = "GET".to_string();
                                                    j.body.clear();
                                                }
                                            }
                                            Err(e) => finished = Some(Err(e)),
                                        }
                                    } else {
                                        finished = Some(Ok(resp));
                                    }
                                } else {
                                    finished = Some(Ok(resp));
                                }
                            }
                            Ok(None) => {
                                if closed && self.socks[sid].rx.is_empty() {
                                    finished = Some(Err("connection closed before response".to_string()));
                                }
                            }
                            Err(e) => finished = Some(Err(e)),
                        }
                    }
                }
            }
            if let Some(r) = finished {
                let j = self.jobs.remove(i);
                if let Some(s) = j.sock {
                    if self.socks[s].state != TcpState::Closed {
                        self.tcp_close(s);
                    }
                }
                self.done.push((j.id, r));
            } else {
                i += 1;
            }
        }
    }

    // ------------------------------------------------------------------ periodic
    pub fn tick(&mut self, now_ms: u64) {
        self.now = now_ms;
        // DHCP retries
        if (self.dhcp_state == 1 || self.dhcp_state == 2) && now_ms.saturating_sub(self.dhcp_at) > 2000 {
            self.dhcp_at = now_ms;
            self.dhcp_state = 1;
            self.dhcp_xid = self.dhcp_xid.wrapping_add(1);
            self.dhcp_send(1, None, None);
        }
        // DNS (re)send
        if self.configured {
            let mut sends = Vec::new();
            let mut gone = Vec::new();
            for p in self.dns_pending.iter_mut() {
                if now_ms.saturating_sub(p.sent_at) > 1500 || p.sent_at == 0 {
                    if p.tries >= 4 {
                        gone.push(p.name.clone());
                    } else {
                        p.tries += 1;
                        p.sent_at = now_ms.max(1);
                        sends.push((p.name.clone(), p.id));
                    }
                }
            }
            for n in gone {
                self.dns_pending.retain(|p| p.name != n);
                self.dns_cache.insert(n, [0; 4]);
            }
            for (n, id) in sends {
                self.dns_send(&n, id);
            }
        }
        // ARP wait expiry
        self.arp_wait.retain(|(_, _, t)| now_ms.saturating_sub(*t) < 3000);
        self.tcp_service();
        self.http_service();
    }
}

pub fn split_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = if let Some(r) = url.strip_prefix("http://") {
        r
    } else if url.starts_with("https://") {
        return Err("https is not supported by the native stack".to_string());
    } else {
        return Err(format!("unsupported url: {}", url));
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match hostport.rfind(':') {
        Some(i) => (&hostport[..i], hostport[i + 1..].parse::<u16>().map_err(|_| "bad port".to_string())?),
        None => (hostport, 80),
    };
    if host.is_empty() {
        return Err("empty host".to_string());
    }
    let path = path.split('#').next().unwrap_or("/");
    Ok((host.to_string(), port, if path.is_empty() { "/".to_string() } else { path.to_string() }))
}

/// Resolve `href` against `base` (absolute, scheme-relative, root-relative and relative forms).
pub fn resolve_url(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") || href.starts_with("data:") || href.starts_with("kite://") {
        return href.to_string();
    }
    let scheme_end = base.find("://").map(|i| i + 3).unwrap_or(0);
    let after = &base[scheme_end..];
    let host_end = after.find('/').map(|i| scheme_end + i).unwrap_or(base.len());
    let origin = &base[..host_end];
    if let Some(r) = href.strip_prefix("//") {
        return format!("{}//{}", &base[..scheme_end - 2], r);
    }
    if href.starts_with('/') {
        return format!("{}{}", origin, href);
    }
    let path = &base[host_end..];
    let path = path.split(['?', '#']).next().unwrap_or("");
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "/",
    };
    let mut segs: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    let (hp, tail) = match href.find(['?', '#']) {
        Some(i) => (&href[..i], &href[i..]),
        None => (href, ""),
    };
    let trailing = hp.ends_with('/');
    for part in hp.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    let mut out = format!("{}/{}", origin, segs.join("/"));
    if trailing && !out.ends_with('/') {
        out.push('/');
    }
    out.push_str(tail);
    out
}

/// Parse an HTTP/1.x response out of `buf`. Ok(None) = need more data.
fn parse_response(buf: &[u8], closed: bool) -> Result<Option<HttpResponse>, String> {
    let Some(hend) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { return Ok(None) };
    let head = core::str::from_utf8(&buf[..hend]).map_err(|_| "bad response header".to_string())?;
    let mut lines = head.split("\r\n");
    let status_line = lines.next().ok_or("empty response")?;
    let mut sl = status_line.split(' ');
    let ver = sl.next().unwrap_or("");
    if !ver.starts_with("HTTP/1.") {
        return Err("not an HTTP response".to_string());
    }
    let status: u16 = sl.next().and_then(|s| s.parse().ok()).ok_or("bad status")?;
    let mut headers = Vec::new();
    for l in lines {
        if let Some(c) = l.find(':') {
            headers.push((l[..c].trim().to_string(), l[c + 1..].trim().to_string()));
        }
    }
    let get = |n: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| v.as_str());
    let body_raw = &buf[hend + 4..];
    let chunked = get("transfer-encoding").map(|v| v.to_ascii_lowercase().contains("chunked")).unwrap_or(false);
    let no_body = status == 204 || status == 304 || (100..200).contains(&status);
    let body: Vec<u8>;
    if no_body {
        body = Vec::new();
    } else if chunked {
        let mut out = Vec::new();
        let mut p = 0;
        loop {
            let Some(le) = body_raw[p..].windows(2).position(|w| w == b"\r\n") else { return if closed { Err("truncated chunked body".into()) } else { Ok(None) } };
            let size_str = core::str::from_utf8(&body_raw[p..p + le]).map_err(|_| "bad chunk")?;
            let size = usize::from_str_radix(size_str.split(';').next().unwrap_or("").trim(), 16).map_err(|_| "bad chunk size".to_string())?;
            p += le + 2;
            if size == 0 {
                break;
            }
            if p + size + 2 > body_raw.len() {
                return if closed { Err("truncated chunked body".into()) } else { Ok(None) };
            }
            out.extend_from_slice(&body_raw[p..p + size]);
            p += size + 2;
        }
        body = out;
    } else if let Some(cl) = get("content-length").and_then(|v| v.parse::<usize>().ok()) {
        if body_raw.len() < cl {
            return if closed { Err("truncated body".into()) } else { Ok(None) };
        }
        body = body_raw[..cl].to_vec();
    } else {
        if !closed {
            return Ok(None);
        }
        body = body_raw.to_vec();
    }
    Ok(Some(HttpResponse { status, headers, body, url: String::new() }))
}

/// Build an HTTP/1.1 response (used by tests and the QEMU smoke server).
pub fn build_response(status: u16, ctype: &str, body: &[u8]) -> Vec<u8> {
    let mut r = format!("HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", status, ctype, body.len()).into_bytes();
    r.extend_from_slice(body);
    r
}
