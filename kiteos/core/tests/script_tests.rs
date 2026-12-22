use kite_core::script::{Interp, Value};

fn ev(src: &str) -> String {
    let mut it = Interp::new();
    match it.eval_str(src) {
        Ok(v) => v.display(),
        Err(e) => format!("ERR {}", e),
    }
}

fn run_get(src: &str, expr: &str) -> String {
    let mut it = Interp::new();
    if let Err(e) = it.run(src) {
        return format!("RUNERR {}", e);
    }
    match it.eval_str(expr) {
        Ok(v) => v.display(),
        Err(e) => format!("ERR {}", e),
    }
}

#[test]
fn arithmetic_and_strings() {
    assert_eq!(ev("1 + 2 * 3"), "7");
    assert_eq!(ev("'a' + 1 + 2"), "a12");
    assert_eq!(ev("10 % 4"), "2");
    assert_eq!(ev("2 ** 10"), "1024");
    assert_eq!(ev("(5 > 3) ? 'y' : 'n'"), "y");
    assert_eq!(ev("'abc'.toUpperCase() + 'xyz'.length"), "ABC3");
    assert_eq!(ev("`n=${1+2}!`"), "n=3!");
    assert_eq!(ev("0.1 + 0.2 > 0.3"), "true");
    assert_eq!(ev("7 / 2"), "3.5");
    assert_eq!(ev("1 << 4 | 3"), "19");
    assert_eq!(ev("-5 >>> 28"), "15");
}

#[test]
fn functions_and_closures() {
    let src = "
      function counter() { let n = 0; return () => { n += 1; return n; }; }
      const c = counter(); c(); c();
      function fib(n) { return n < 2 ? n : fib(n-1) + fib(n-2); }
    ";
    assert_eq!(run_get(src, "c()"), "3");
    assert_eq!(run_get(src, "fib(15)"), "610");
}

#[test]
fn objects_arrays_methods() {
    let src = "
      let o = { a: 1, b: [1,2,3], f() { return this.a + 1; } };
      let arr = [5, 3, 9, 1];
      arr.sort((x, y) => x - y);
      let m = arr.map(x => x * 2).filter(x => x > 4);
      let sum = arr.reduce((a, b) => a + b, 0);
      let copy = [...arr, 10];
      let o2 = { ...o, c: 3 };
    ";
    assert_eq!(run_get(src, "o.f()"), "2");
    assert_eq!(run_get(src, "arr.join(',')"), "1,3,5,9");
    assert_eq!(run_get(src, "m.join('-')"), "6-10-18");
    assert_eq!(run_get(src, "sum"), "18");
    assert_eq!(run_get(src, "copy.length"), "5");
    assert_eq!(run_get(src, "o2.c + o2.a"), "4");
    assert_eq!(run_get(src, "JSON.stringify({x:[1,'a',null]})"), "{\"x\":[1,\"a\",null]}");
    assert_eq!(run_get(src, "JSON.parse('{\"k\":[1,2,{\"z\":true}]}').k[2].z"), "true");
}

#[test]
fn control_flow() {
    let src = "
      let t = 0;
      for (let i = 0; i < 10; i++) { if (i % 2) continue; if (i > 6) break; t += i; }
      let w = 0; while (w < 5) w++;
      let s = ''; for (const ch of 'abc') s += ch.toUpperCase();
      let ks = []; for (const k in {x:1,y:2}) ks.push(k);
      let sw; switch (3) { case 1: sw='one'; break; case 3: sw='three'; case 4: sw+='!'; break; default: sw='d'; }
      let caught; try { null.x; } catch (e) { caught = e.name; } finally { caught += '+f'; }
    ";
    assert_eq!(run_get(src, "t"), "12");
    assert_eq!(run_get(src, "w"), "5");
    assert_eq!(run_get(src, "s"), "ABC");
    assert_eq!(run_get(src, "ks.join('')"), "xy");
    assert_eq!(run_get(src, "sw"), "three!");
    assert_eq!(run_get(src, "caught"), "TypeError+f");
}

#[test]
fn budget_stops_infinite_loop() {
    let mut it = Interp::new();
    it.limit = 100_000;
    let r = it.run("while (true) {}");
    assert!(r.is_err());
    assert!(it.halted);
    // catch must not swallow a timeout
    let mut it = Interp::new();
    it.limit = 100_000;
    let r = it.run("try { while (true) {} } catch (e) { }");
    assert!(r.is_err());
}

#[test]
fn math_builtins() {
    assert_eq!(ev("Math.floor(3.7)"), "3");
    assert_eq!(ev("Math.max(1, 9, 4)"), "9");
    assert_eq!(ev("Math.round(2.5)"), "3");
    assert_eq!(ev("Math.sqrt(144)"), "12");
    assert_eq!(ev("Math.abs(-4)"), "4");
    assert_eq!(ev("(Math.sin(Math.PI / 2)).toFixed(3)"), "1.000");
    assert_eq!(ev("Math.pow(2, 0.5).toFixed(4)"), "1.4142");
    assert_eq!(ev("parseInt('42px')"), "42");
    assert_eq!(ev("parseFloat('3.5e1x')"), "35");
    assert_eq!(ev("(255).toString(16)"), "ff");
}

#[test]
fn errors_are_reported() {
    assert!(ev("nope + 1").starts_with("ERR ReferenceError"));
    assert!(ev("(function(){ return 1 +; })()").starts_with("ERR"));
    let mut it = Interp::new();
    assert!(it.run("let x = ;").is_err());
}

#[test]
fn native_binding_roundtrip() {
    let mut it = Interp::new();
    it.define_global("twice", Value::native(|_, _, a| Ok(Value::Num(a[0].to_num() * 2.0))));
    it.run("let r = twice(21); console.log('hi', r);").unwrap();
    assert_eq!(it.eval_str("r").unwrap().display(), "42");
    assert_eq!(it.logs[0], "hi 42");
}

#[test]
fn string_methods() {
    assert_eq!(ev("'a,b,c'.split(',').length"), "3");
    assert_eq!(ev("'  hi '.trim()"), "hi");
    assert_eq!(ev("'abcdef'.slice(-3)"), "def");
    assert_eq!(ev("'abc'.padStart(5, '0')"), "00abc");
    assert_eq!(ev("'hello world'.replace('o', '0')"), "hell0 world");
    assert_eq!(ev("'x'.repeat(3)"), "xxx");
    assert_eq!(ev("'abc'.indexOf('c')"), "2");
}

#[test]
fn promises_then_chain_and_all() {
    let src = "var out=[]; Promise.resolve(1).then(function(v){out.push('a'+v); return v+1;}).then(function(v){out.push('b'+v); throw 'x';}).catch(function(e){out.push('c'+e);}).finally(function(){out.push('f');});
      Promise.all([1, Promise.resolve(2), new Promise(function(r){ r(3); })]).then(function(v){ out.push(v.join('-')); });
      out.push('sync');";
    assert_eq!(run_get(src, "out.join(',')"), "sync,a1,b2,1-2-3,cx,f");
}

#[test]
fn async_await_basics() {
    let src = "var log=[];
      async function inc(x){ return x+1; }
      async function main(){
        log.push('start');
        var a = await inc(1);
        log.push('a'+a);
        var b = (await inc(a)) * 10;
        log.push('b'+b);
        try { await Promise.reject('boom'); } catch (e) { log.push('caught '+e); } finally { log.push('fin'); }
        for (var i=0;i<3;i++){ if (i==1) continue; await inc(i); log.push('i'+i); }
        var k = 0;
        while (k < 2) { k += await inc(0); }
        var arr = [10,20];
        for (var v of arr) { log.push('v'+(await inc(v))); }
        if (await inc(0) == 1) { log.push('if'); }
        return log.length;
      }
      var res; main().then(function(n){ res = n; });
      log.push('after');";
    let r = run_get(src, "log.join(',') + '|' + res");
    assert_eq!(r, "start,after,a2,b30,caught boom,fin,i0,i2,v11,v21,if|11");
}

#[test]
fn async_arrow_and_rejection() {
    let src = "var out=[]; var f = async (x) => (await Promise.resolve(x)) * 2;
      var g = async function(){ throw new Error('bad'); };
      f(21).then(function(v){ out.push(v); });
      g().catch(function(e){ out.push(e.message); });
      var timers = async () => { var s = 0; for (var i=0;i<3;i++){ s += await f(i); } return s; };
      timers().then(function(v){ out.push('s'+v); });";
    assert_eq!(run_get(src, "out.join(',')"), "bad,42,s6");
}

#[test]
fn async_waits_for_pending_promise() {
    let src = "var res=''; var resolveLater; var p = new Promise(function(r){ resolveLater = r; });
      async function w(){ var v = await p; res = 'got ' + v; }
      w(); var before = res; resolveLater(7);";
    assert_eq!(run_get(src, "'[' + before + ']' + res"), "[]got 7");
}
