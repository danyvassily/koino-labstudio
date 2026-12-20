use crate::{state::{SharedState, ServerState,unix_now},colab_runtime as cr};
use std::{path::Path,fs,io::{Read,Write},os::unix::fs::OpenOptionsExt,process::{Child,Command,Output,Stdio},sync::{Arc,Mutex,atomic::{AtomicUsize,AtomicBool,Ordering::SeqCst}},thread,time::{Instant,Duration}};
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
pub fn save(path:&Path,data:&[u8])->std::io::Result<()> {
    let tmp=path.with_extension(crate::config::random_hex_token(8));
    let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&tmp)?;
    f.write_all(data)?; f.sync_all()?; fs::rename(tmp,path)
}
pub fn admin(dir:&Path)->String{
    if cfg!(test){return "fixture-admin".into()}
    let p=dir.join("admin.key");
    if let Ok(k)=fs::read_to_string(&p) && k.trim().len()>=32{return k.trim().into()}
    let k=crate::config::random_hex_token(32);save(&p,k.as_bytes()).expect("private control key");k
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(default)]
pub struct Policy{
    pub queue:usize,pub wait_s:u64,pub max_minutes:u64,pub session_cu:f64,
    pub daily_cu:f64,pub monthly_cu:f64,pub allow_wake:bool,pub stop_at_limit:bool,
    pub profile:String,pub slots:usize,pub thinking:String,pub speculative:bool,
    pub cache_gb:u64,pub router:bool,pub kv:String,pub flash:String,pub engram:String,
    pub per_client:usize,pub compression:bool,pub ssh_compression:bool,pub spec_verdict:std::collections::BTreeMap<String,String>,
    pub auto_failover:bool,pub fallback_order:Vec<String>,
    pub mac_local_model:String,
    pub personal_gpu_url:String,pub personal_gpu_model:String,
    pub allow_external_fallback:bool,pub external_api_url:String,pub external_api_model:String
}
pub fn default_fallback_order()->Vec<String>{
    vec!["colab".into(),"mac_local".into(),"personal_gpu".into(),"external_api".into()]
}
impl Default for Policy{
    fn default()->Self{Self{queue:8,wait_s:600,max_minutes:120,session_cu:0.,daily_cu:0.,monthly_cu:0.,allow_wake:false,stop_at_limit:true,profile:"AUTO".into(),slots:1,thinking:"AUTO".into(),speculative:false,cache_gb:64,router:false,kv:"auto".into(),flash:"auto".into(),engram:"auto".into(),per_client:2,compression:false,ssh_compression:true,spec_verdict:Default::default(),auto_failover:false,fallback_order:default_fallback_order(),mac_local_model:String::new(),personal_gpu_url:String::new(),personal_gpu_model:String::new(),allow_external_fallback:false,external_api_url:String::new(),external_api_model:String::new()}}
}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Lease{pub name:String,pub endpoint:String,pub since:u64,pub balance:f64,pub owned:bool}
pub struct Lab{
    pub line:Mutex<Line>,pub wake_cv:std::sync::Condvar,pub op:Mutex<()>,pub policy:Mutex<Policy>,pub phase:Mutex<String>,pub pending:AtomicUsize,
    pub benching:AtomicBool,pub waking:AtomicBool,pub cancel:AtomicBool,pub lease:Mutex<Option<Lease>>,pub hw:Mutex<Value>,
    pub units:Mutex<Value>,pub history:Mutex<std::collections::VecDeque<Value>>,pub started:Instant,pub active:AtomicUsize
}
fn read<T:serde::de::DeserializeOwned>(dir:&Path,name:&str)->Option<T>{serde_json::from_slice(&fs::read(dir.join(name)).ok()?).ok()}
impl Lab{
    pub fn new(dir:&Path)->Self{Self{units:Mutex::new(crate::cost::new(dir)),line:Mutex::new(Line::default()),wake_cv:std::sync::Condvar::new(),history:Mutex::new(Default::default()),op:Mutex::new(()),policy:Mutex::new(read(dir,"policy.json").unwrap_or_default()),phase:Mutex::new("unknown".into()),pending:0.into(),benching:false.into(),waking:false.into(),cancel:false.into(),lease:Mutex::new(read(dir,"lease.json")),hw:Mutex::new(Value::Null),started:Instant::now(),active:0.into()}}
    pub fn busy(&self)->bool{self.benching.load(SeqCst)||self.active.load(SeqCst)>0||self.pending.load(SeqCst)>0||self.waking.load(SeqCst)}
}
pub fn phase(s:&SharedState,p:&str){*s.lab.phase.lock().unwrap()=p.into();s.lab.wake_cv.notify_all()}
pub fn error(s:&SharedState,msg:&str){phase(s,"error");let mut g=s.inner.lock().unwrap();g.last_error=Some(crate::state::sanitize_text(msg));g.state=ServerState::Error;drop(g);s.lab.wake_cv.notify_all()}
pub fn run(cmd:&mut Command,secs:u64)->std::io::Result<Output>{
    let child=cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    wait(child,secs,None)
}
pub fn wait(mut child:Child,secs:u64,cancel:Option<&SharedState>)->std::io::Result<Output>{
    let start=Instant::now();
    let mut out=child.stdout.take().unwrap(); let mut err=child.stderr.take().unwrap();
    let drain=|f:&mut dyn Read|{let mut b=Vec::new();let _=f.take(4194304).read_to_end(&mut b);b};
    let (tx,rx)=std::sync::mpsc::channel();
    let a=thread::spawn(move||{
        use std::io::BufRead;
        let mut bytes=Vec::new();
        for line in std::io::BufReader::new(&mut out).lines().map_while(Result::ok){
            if line.starts_with("KOINO_"){let _=tx.send(line.clone());}
            if bytes.len()<4_000_000||line.starts_with("KOINO_REPORT "){bytes.extend(line.bytes());bytes.push(b'\n')}
        }
        bytes
    });let b=thread::spawn(move||drain(&mut err));
    loop{
        if let Some(s)=cancel{
            for line in rx.try_iter(){
                if line.contains("KOINO_STAGE loading"){phase(s,"loading")}
                if let Some(data)=line.strip_prefix("KOINO_PROGRESS ") && let Ok(v)=serde_json::from_str::<Value>(data){
                    s.lab.hw.lock().unwrap()["progress"]=v;
                }
                if let Some(d)=line.strip_prefix("KOINO_DIAG "){
                    s.push_log(&format!("[colab] {}",crate::state::sanitize_text(d)));
                }
                if let Some(m)=line.strip_prefix("KOINO_VISION_MMPROJ "){
                    s.push_log(&format!("Vision projector active: {}",crate::state::sanitize_text(m)));
                }
            }
        }
        if let Some(status)=child.try_wait()?{return Ok(Output{status,stdout:a.join().unwrap_or_default(),stderr:b.join().unwrap_or_default()})}
        if start.elapsed().as_secs()>=secs||cancel.is_some_and(|c|c.lab.cancel.load(SeqCst)){let _=child.kill();let _=child.wait();return Err(std::io::Error::other("Colab timed out or cancelled"))}
        thread::sleep(Duration::from_millis(100))
    }
}
pub fn sessions(s:&SharedState)->Result<Vec<crate::state::DetectedColabSession>,String>{
    let bin=cr::find_binary("colab").ok_or("Missing Colab")?;
    let o=run(cr::colab_command(&bin,&s.data_dir).arg("sessions"),35).map_err(|e|e.to_string())?;
    if !o.status.success(){return Err("Cannot confirm Colab assignments".into())}
    let txt=String::from_utf8_lossy(&o.stdout);
    let list=cr::parse_colab_sessions_output(&txt);
    if list.is_empty()&&!txt.to_lowercase().contains("no active"){return Err("Unknown Colab response".into())}
    let mut g=s.inner.lock().unwrap();g.active_sessions=list.len() as u32;g.detected_sessions=list.clone();Ok(list)
}
pub fn record(s:&SharedState,name:&str,owned:bool)->Result<(),String>{
    let x=sessions(s)?.into_iter().find(|x|x.name==name).ok_or("Assignment not confirmed")?;
    let mut guard=s.lab.lease.lock().unwrap();
    if let Some(l)=guard.as_ref(){
        if l.endpoint==x.endpoint&&l.name==x.name{return Ok(())}
        return Err("Different active lease".into())
    }
    let l=Lease{name:name.into(),endpoint:x.endpoint,since:unix_now(),balance:s.inner.lock().unwrap().balance.unwrap_or(0.),owned};
    save(&s.data_dir.join("lease.json"),&serde_json::to_vec(&l).unwrap()).map_err(|e|e.to_string())?;
    *guard=Some(l);Ok(())
}
pub fn clear(s:&SharedState){
    let _=fs::remove_file(s.data_dir.join("resume.json"));
    *s.lab.lease.lock().unwrap()=None;let _=fs::remove_file(s.data_dir.join("lease.json"));
}
pub fn close(s:&SharedState,target:&str)->Result<bool,String>{
    let l=s.lab.lease.lock().unwrap().clone().ok_or("No verified KOINO lease")?;
    if target!=l.name && target!=l.endpoint{return Err("Unmanaged target".into())}
    if !l.owned{clear(s);return Ok(false)}
    let list=sessions(s)?;
    if list.iter().any(|a|a.endpoint==l.endpoint){
        if !list.iter().any(|a|a.name==l.name&&a.endpoint==l.endpoint){return Err("Assignment identity changed".into())}
        let bin=cr::find_binary("colab").ok_or("Missing Colab")?;
        let o=run(cr::colab_command(&bin,&s.data_dir).args(["stop","-s",&l.name]),60).map_err(|e|e.to_string())?;
        if !o.status.success(){return Err("Google did not confirm stop".into())}
        if sessions(s)?.iter().any(|a|a.endpoint==l.endpoint){return Err("GPU still assigned".into())}
    }
    clear(s);Ok(true)
}
pub fn recover(s:&Arc<SharedState>){
    if s.no_colab.load(SeqCst){return}
    let lease=s.lab.lease.lock().unwrap().clone();
    if let Some(l)=lease{
        match sessions(s){
            Ok(list) if list.iter().any(|a|a.endpoint==l.endpoint && a.name==l.name)=>{
                phase(s,"reconnecting");let mut g=s.inner.lock().unwrap();g.session_name=Some(l.name);g.started_at=Some(l.since);g.last_message=Some("Reconnect existing session".into());drop(g);
                let state=s.clone();
                thread::spawn(move||cr::reconnect(&state));
            },
            Ok(list) if list.iter().any(|a|a.endpoint==l.endpoint)=>phase(s,"unknown"),
            Ok(_)=>{clear(s);phase(s,"offline")},
            Err(_)=>phase(s,"unknown")
        }
    }else if s.inner.lock().unwrap().prerequisites.google_authenticated {phase(s,"offline")}
}
pub fn allowed(s:&SharedState,wake:bool)->bool{
    let p=s.lab.policy.lock().unwrap().clone();
    if s.config.read().unwrap().execution_mode=="mac_local"{return true}
    let mut budget=p.clone();
    if s.lab.lease.lock().unwrap().is_none(){budget.session_cu=0.}
    let book=s.lab.units.lock().unwrap().clone();
    if crate::cost::cap(&budget,&book)>=1.{return false}
    if wake && book["sample_at"].as_u64().is_none_or(|t|unix_now().saturating_sub(t)>120){return false}
    if wake&&(!p.allow_wake||p.session_cu<=0.){return false}
    let lease=s.lab.lease.lock().unwrap().clone();let g=s.inner.lock().unwrap();
    if let Some(l)=lease{
        let elapsed=unix_now().saturating_sub(l.since);
        if p.max_minutes>0&&elapsed>=p.max_minutes*60{return false}
        // Account samples can lag. Also bound admission by the last reported burn rate.
        if let Some(rate)=g.usage_rate.filter(|r| *r>0.) {
            let estimate=rate*(elapsed+15) as f64/3600.;
            let current=if book["lease"]==l.name {book["session"].as_f64().unwrap_or_default()}else{0.};
            if (p.session_cu>0. && estimate>=p.session_cu)
                || (p.daily_cu>0. && book["day"].as_f64().unwrap_or_default()+estimate-current>=p.daily_cu)
                || (p.monthly_cu>0. && book["month"].as_f64().unwrap_or_default()+estimate-current>=p.monthly_cu){return false}
        }
        if p.session_cu>0. && g.balance.is_none_or(|b|l.balance-b>=p.session_cu){return false}
    }
    !wake||g.balance.is_some_and(|b|b>0.)
}
pub fn snapshot(s:&SharedState)->Value{
    let phase=s.lab.phase.lock().unwrap().clone();
    let policy=s.lab.policy.lock().unwrap().clone();
    let lease=s.lab.lease.lock().unwrap().clone();
    let recent=s.lab.history.lock().unwrap().clone();
    let ctx=s.config.read().unwrap().context_length;
    let summary=crate::context::summary(recent.iter().find(|r|r["channel"]=="text"),ctx as u64);
    let secrets=json!({
        "personal_gpu_key_present":crate::config::has_local_secret(&s.data_dir,"personal_gpu_key"),
        "external_api_key_present":crate::config::has_local_secret(&s.data_dir,"external_api_key")
    });
    json!({"cost":s.lab.units.lock().unwrap().clone(),"clients":s.lab.line.lock().unwrap().clients.clone(),"context":summary,"recent":recent,"phase":if s.lab.active.load(SeqCst)>0{"generating"}else{&phase},"policy":policy,"secrets":secrets,"owned":lease.is_some_and(|l|l.owned),"waiting":s.lab.pending.load(SeqCst),"active":s.lab.active.load(SeqCst),"hardware":s.lab.hw.lock().unwrap().clone(),"uptime":s.lab.started.elapsed().as_secs()})
}


#[derive(Default)]
pub struct Line{
    next:u64, tickets:Vec<(u64,String,Instant)>,
    clients:std::collections::BTreeMap<String,usize>,
}
impl Line{
    fn join(&mut self,client:&str)->u64{
        self.next+=1;self.tickets.push((self.next,client.into(),Instant::now()));self.next
    }
    fn pick(&self,limit:usize)->Option<u64>{
        self.tickets.iter().filter(|(_,name,_)|self.clients.get(name).copied().unwrap_or(0)<limit)
            .min_by_key(|(id,name,when)|{
                let priority=if when.elapsed().as_secs()>=8{0}else if name=="Hermes Agent"{1}else{2};
                (priority,*id)
            }).map(|x|x.0)
    }
}
pub struct Permit(Arc<SharedState>,String);
impl Drop for Permit{
    fn drop(&mut self){
        let s=&self.0;
        let mut line=s.lab.line.lock().unwrap();
        if let Some(n)=line.clients.get_mut(&self.1){*n-=1;if *n==0{line.clients.remove(&self.1);}}
        s.touch_activity();
        s.lab.active.fetch_sub(1,SeqCst);
        drop(line);
        s.lab.wake_cv.notify_all();
    }
}
#[allow(dead_code)]
pub fn admit(s:&Arc<SharedState>,socket:&std::net::TcpStream,client:&str,local:bool)->Result<Permit,&'static str>{
    admit_with_wake(s,socket,client,local,true)
}
pub fn admit_with_wake(s:&Arc<SharedState>,socket:&std::net::TcpStream,client:&str,local:bool,key_allow_wake:bool)->Result<Permit,&'static str>{
    let p=s.lab.policy.lock().unwrap().clone();
    if s.lab.pending.fetch_add(1,SeqCst)>=p.queue{
        s.lab.pending.fetch_sub(1,SeqCst);return Err("queue full")
    }
    let id=s.lab.line.lock().unwrap().join(client);
    let result=(||{
        let start=Instant::now();
        let _=socket.set_read_timeout(Some(Duration::from_millis(5)));
        let mut requested=false;
        loop {
            if !local&&!allowed(s,false){return Err("budget exhausted")}
            if matches!(socket.peek(&mut [0u8;1]),Ok(0)){return Err("client left")}
            let mode=s.current_state();
            if local || mode==ServerState::Running || s.no_colab.load(SeqCst){
                let cap=s.lab.hw.lock().unwrap()["plan"]["slots"].as_u64().unwrap_or(1) as usize;
                let mut line=s.lab.line.lock().unwrap();
                if s.lab.active.load(SeqCst)<cap && line.pick(p.per_client)==Some(id){
                    s.lab.active.fetch_add(1,SeqCst);
                    *line.clients.entry(client.into()).or_default()+=1;
                    return Ok(Permit(s.clone(),client.into()))
                }
            }else if mode==ServerState::Stopped && !requested{
                if !key_allow_wake||!s.config.read().unwrap().auto_wake||!allowed(s,true){return Err("wake not authorized")}
                requested=true;
                if !s.lab.waking.swap(true,SeqCst){
                    let st=s.clone();
                    thread::spawn(move||{cr::start_runtime(st.clone());st.lab.waking.store(false,SeqCst);});
                }
            }else if matches!(mode,ServerState::Stopping|ServerState::Error){return Err("runtime unavailable")}
            if start.elapsed().as_secs()>=p.wait_s{return Err("queue timeout")}
            let line=s.lab.line.lock().unwrap();
            let _=s.lab.wake_cv.wait_timeout(line,Duration::from_millis(40));
        }
    })();
    let _=socket.set_read_timeout(None);
    s.lab.line.lock().unwrap().tickets.retain(|t|t.0!=id);
    s.lab.pending.fetch_sub(1,SeqCst);result
}
#[test]
fn fair_queue(){
    let mut line=Line::default();
    let slow=line.join("A");let fast=line.join("Hermes Agent");
    assert_eq!(line.pick(1),Some(fast));
    line.clients.insert("Hermes Agent".into(),1);assert_eq!(line.pick(1),Some(slow));
    line.clients.clear();line.tickets[0].2-=Duration::from_secs(10);assert_eq!(line.pick(1),Some(slow))
}
