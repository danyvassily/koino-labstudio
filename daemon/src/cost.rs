use crate::{state::{SharedState,unix_now},lab::{save,Policy}};
use serde_json::{Value,json};
use std::{process::Command,sync::atomic::Ordering::SeqCst,fs};

pub fn new(dir:&std::path::Path)->Value{
    fs::read(dir.join("units.json")).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or_else(||json!({}))
}
pub fn cap(p:&Policy,book:&Value)->f64{
    [(p.session_cu,"session"),(p.daily_cu,"day"),(p.monthly_cu,"month")].into_iter()
        .filter(|(limit,_)|*limit>0.).map(|(limit,k)|book[k].as_f64().unwrap_or_default()/limit).fold(0.,f64::max)
}
fn add(book:&mut Value,key:&str,v:f64){book[key]=json!(book[key].as_f64().unwrap_or_default()+v)}
fn apply(book:&mut Value,date:&str,id:&str,balance:f64,model:&str,exclusive:bool)->Vec<u64>{
    let delta=if book["lease"]==id{
        (book["balance"].as_f64().unwrap_or(balance)-balance).max(0.)
    }else{
        book["session"]=json!(0.);book["alerts"]=json!([]);0.
    };
    book["balance"]=json!(balance);book["lease"]=json!(id);
    add(book,"session",delta);
    add(&mut book["days"],date,delta);add(&mut book["months"],&date[..7],delta);
    if exclusive{add(&mut book["models"],model,delta)}else{add(book,"unattributed",delta)}
    book["day"]=book["days"][date].clone();book["month"]=book["months"][&date[..7]].clone();
    vec![50,75,90,100]
}
pub fn sample(s:&SharedState){
    let lease=s.lab.lease.lock().unwrap().clone();
    let (b,rate,count)={
        let g=s.inner.lock().unwrap(); (g.balance,g.usage_rate,g.active_sessions)
    };
    let Some(b)=b else{return};
    let Ok(out)=Command::new("/bin/date").arg("+%Y-%m-%d").output() else{return};
    let date=String::from_utf8_lossy(&out.stdout);let date=date.trim();
    if date.len()!=10||!date.is_ascii(){return}
    let cfg=s.config.read().unwrap().clone();
    let p=s.lab.policy.lock().unwrap().clone();
    let mut book=s.lab.units.lock().unwrap();
    book["sample_at"]=json!(unix_now());
    book["rate"]=json!(rate);book["remaining_h"]=json!(rate.filter(|r|*r>0.).map(|r|b/r));
    let Some(lease)=lease else {
        book["balance"]=json!(b);
        book["day"]=json!(book["days"][date].as_f64().unwrap_or_default());
        book["month"]=json!(book["months"][&date[..7]].as_f64().unwrap_or_default());
        let next=Policy{session_cu:0.,..p};
        book["fraction"]=json!(cap(&next,&book));
        let _=save(&s.data_dir.join("units.json"),book.to_string().as_bytes());
        return
    };
    let first=book["lease"]!=lease.name;
    let thresholds=apply(&mut book,date,&lease.name,if first{lease.balance}else{b},&cfg.model_alias,count==1);
    if first{apply(&mut book,date,&lease.name,b,&cfg.model_alias,count==1);}
    let ratio=cap(&p,&book);
    book["fraction"]=json!(ratio);
    for n in thresholds{
        if ratio*100.>=n as f64 && !book["alerts"].as_array().is_some_and(|a|a.contains(&json!(n))){
            book["alerts"].as_array_mut().unwrap().push(json!(n));
            if !s.no_colab.load(SeqCst){
                let _=Command::new("/usr/bin/osascript").args(["-e",&format!(r#"display notification "Budget GPU {n}%" with title "KOINO labstudio""#)]).spawn();
            }
        }
    }
    let _=save(&s.data_dir.join("units.json"),book.to_string().as_bytes());
}
pub fn set_policy(s:&SharedState,body:&Value)->Result<Value,String>{
    let mut lock=s.lab.policy.lock().unwrap();
    let mut v=serde_json::to_value(&*lock).unwrap();
    for (k,x) in body.as_object().ok_or("Policy object required")?{
        if v.get(k).is_none()||k=="spec_verdict"{return Err("Unknown or protected setting".into())}
        v[k]=x.clone()
    }
    let p:Policy=serde_json::from_value(v.clone()).map_err(|_|"Invalid policy types")?;
    if !matches!(p.slots,0|1|2|4|8)|| !(1..=64).contains(&p.queue)|| !(1..=8).contains(&p.per_client)
        || !(5..=3600).contains(&p.wait_s)|| !(1..=1440).contains(&p.max_minutes)||!(1..=8192).contains(&p.cache_gb)
        || ![p.session_cu,p.daily_cu,p.monthly_cu].iter().all(|n|n.is_finite()&&*n>=0.)
        || (p.allow_wake&&p.session_cu<=0.)
        || !matches!(p.profile.as_str(),"AUTO"|"FAST"|"ECO"|"QUALITY"|"EXPERT")
        || !matches!(p.kv.as_str(),"auto"|"q4_0"|"q8_0"|"f16")
        || !matches!(p.flash.as_str(),"auto"|"on"|"off")
        || !matches!(p.engram.as_str(),"auto"|"on"|"off")
        || !matches!(p.thinking.as_str(),"AUTO"|"OFF"|"LOW"|"MEDIUM"|"HIGH")
        || {
            let valid_tiers=["colab","mac_local","personal_gpu","external_api"];
            let mut seen=std::collections::BTreeSet::new();
            p.fallback_order.is_empty()
                || p.fallback_order.iter().any(|t|!valid_tiers.contains(&t.as_str())||!seen.insert(t.as_str()))
        }
        || (!p.personal_gpu_url.trim().is_empty()
            && !(p.personal_gpu_url.trim().starts_with("http://")||p.personal_gpu_url.trim().starts_with("https://")))
        || (!p.external_api_url.trim().is_empty()
            && !p.external_api_url.trim().starts_with("https://"))
        {return Err("Invalid limits, mode, URL (https:// required for external API), fallback order, or missing wake budget".into())}
    save(&s.data_dir.join("policy.json"),v.to_string().as_bytes()).map_err(|e|e.to_string())?;
    *lock=p;
    Ok(v)
}
#[test]
fn rollover(){
    let mut b=json!({});
    apply(&mut b,"2026-07-14","a",4.,"test",true);
    apply(&mut b,"2026-07-14","a",3.,"test",true);
    apply(&mut b,"2026-07-15","a",1.,"test",false);
    assert_eq!(b["month"],3.);assert_eq!(b["day"],2.);assert_eq!(b["models"]["test"],1.);
    let p=Policy{daily_cu:2.,..Policy::default()};assert_eq!(cap(&p,&b),1.);
    apply(&mut b,"2026-08-01","b",10.,"test",true);
    assert_eq!(cap(&p,&b),0.)
}
