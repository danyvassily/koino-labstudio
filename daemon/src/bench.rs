use crate::state::{SharedState,ServerState};
use crate::{lab,config};
use std::{sync::{Arc,atomic::Ordering::SeqCst},io::Write,process::{Command,Stdio},time::Instant,thread,fs};
use serde_json::{Value,json};

fn percent(v:&[f64],p:f64)->Option<f64>{v.get(((v.len() as f64*p).ceil() as usize).saturating_sub(1)).copied()}
pub fn summary(s:&SharedState)->Value{
    let mut rows:Vec<Value>=fs::read_to_string(s.data_dir.join("benchmarks.jsonl")).unwrap_or_default().lines().rev().take(500).filter_map(|x|serde_json::from_str(x).ok()).collect();
    rows.reverse();
    let series=rows.last().and_then(|r|r["series"].as_str());
    let latest:Vec<_>=rows.iter().filter(|r|r["series"].as_str()==series).collect();
    let mut v:Vec<_>=latest.iter().filter(|r|r["error"].is_null()).filter_map(|r|r["total_ms"].as_f64()).collect();
    v.sort_by(f64::total_cmp);
    let ok=latest.iter().filter(|r|r["ok"]==true).count();
    json!({"running":s.lab.benching.load(SeqCst),"rows":rows,"n":latest.len(),"passed":ok,"errors":latest.len()-v.len(),"p50_ms":percent(&v,0.5),"p95_ms":percent(&v,0.95)})
}
fn values(body:&Value,k:&str,default:u64,valid:&[u64],max:u64)->Result<Vec<u64>,String>{
    let Some(xs)=body[k].as_array() else{return Ok(vec![default])};
    if xs.len()>8 || xs.is_empty(){return Err("Invalid sweep".into())}
    xs.iter().map(|n|n.as_u64().filter(|v|*v<=max&&valid.contains(v)).ok_or_else(||format!("Unsupported {k}"))).collect()
}
pub fn start(s:&Arc<SharedState>,body:&Value)->Result<Value,String>{
    if s.current_state()!=ServerState::Running || !lab::allowed(s,false){return Err("Start an authorized model first".into())}
    let cfg=s.config.read().unwrap().clone();
    let p=s.lab.policy.lock().unwrap().clone();
    let remote=cfg.execution_mode!="mac_local";
    let mut seconds=body["seconds"].as_u64().unwrap_or(120).clamp(10,1800);
    if remote{
        if !s.lab.lease.lock().unwrap().as_ref().is_some_and(|l|l.owned){return Err("Benchmark requires a dedicated KOINO allocation".into())}
        let rate=s.inner.lock().unwrap().usage_rate.filter(|x|*x>0.).ok_or("Refresh Colab usage before measuring")?;
        let limit=body["units"].as_f64().filter(|x|*x>0.&&*x<=p.session_cu).ok_or("Explicit budget required, bounded by session allowance")?;
        if body["confirmed"]!=true{return Err("Explicit confirmation required".into())}
        seconds=seconds.min((limit*3600./rate) as u64);
        if seconds<5{return Err("Budget too small".into())}
    }
    let slots=s.lab.hw.lock().unwrap()["plan"]["slots"].as_u64().unwrap_or(1);
    let clients=values(body,"clients",1,&[1,2,4,8],slots)?;
    let contexts=values(body,"contexts",0,&[0,2048,4096,8192,16384,32768,65536,131072],cfg.context_length.into())?;
    let repeats=body["repeats"].as_u64().unwrap_or(3).clamp(1,20);
    let id=config::random_hex_token(8);
    let script=s.data_dir.join("benchmark.py");
    lab::save(&script,include_bytes!("bootstrap/benchmark.py")).map_err(|e|e.to_string())?;
    let args=json!({"model":cfg.model_alias,"engine":if remote{"llama.cpp"}else{"ollama"},"profile":p.profile,
        "id":id,"seconds":seconds,"clients":clients,"contexts":contexts,"repeats":repeats,
        "hardware":s.lab.hw.lock().unwrap().clone(),"port":cfg.llm_listen_port});
    let py=crate::colab_runtime::find_binary("python3").ok_or("Missing python3")?;
    if s.lab.benching.swap(true,SeqCst){return Err("Already measuring".into())}
    let _=fs::remove_file(s.data_dir.join("cancel-bench"));
    let state=s.clone();
    thread::spawn(move||{
        let s=state;
        let result=(||->std::io::Result<()>{
            let mut child=Command::new(py).arg(script).arg(&s.data_dir).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
            child.stdin.take().unwrap().write_all(args.to_string().as_bytes())?;
            let start=Instant::now();
            while child.try_wait()?.is_none(){
                if start.elapsed().as_secs()>=seconds||!lab::allowed(&s,false)||s.data_dir.join("cancel-bench").exists(){
                    let _=child.kill();let _=child.wait();break
                }
                thread::sleep(std::time::Duration::from_millis(250))
            }
            if !child.wait()?.success(){return Err(std::io::Error::other("Benchmark interrupted"))}
            Ok(())
        })();
        if result.is_err(){s.push_log("Benchmark interrupted. Completed rows are preserved.")}
        s.lab.benching.store(false,SeqCst);
    });
    Ok(json!({"series":id,"seconds":seconds}))
}
#[test]
fn distributions(){
    assert_eq!(percent(&[],0.5),None);
    assert_eq!(percent(&[2.,4.,9.],0.95),Some(9.));
    assert!(values(&json!({"clients":[1,4]}),"clients",1,&[1,2,4,8],2).is_err())
}
