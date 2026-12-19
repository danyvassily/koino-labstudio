use serde_json::{Value,json};

pub fn summary(last:Option<&Value>, capacity:u64)->Value {
    let Some(last)=last else{return Value::Null};
    let Some(prompt)=last["prompt"].as_u64().filter(|n|*n>0) else{return Value::Null};
    let used=prompt.saturating_add(last["completion"].as_u64().unwrap_or_default());
    let ratio=last["cached"].as_u64().filter(|v|*v<=prompt).map(|v|v as f64/prompt as f64);
    json!({"limit":capacity,"used":used,"remaining":capacity.saturating_sub(used),
           "reuse":ratio,"saturated":used.saturating_mul(10)>=capacity*9})
}

// An explicit preview. Neither persisted histories nor forwarded requests are mutated.
// Only duplicate, caller-designated reference blocks can be reduced.
pub fn preview(body:&Value)->Result<Value,String>{
    if body["compressed"]==true || body["managed_by"]=="hermes"{return Err("Context already managed".into())}
    let mut messages=body["messages"].as_array().ok_or("messages required")?.clone();
    let mut seen=std::collections::BTreeMap::new();
    let mut removed=0;
    for (index,m) in messages.iter_mut().enumerate(){
        if m["role"]!="user" || m["reference_only"]!=true || m.get("tool_calls").is_some() || m.get("tool_call_id").is_some(){continue}
        let Some(text)=m["content"].as_str().filter(|s|s.len()>96) else{continue};
        if let Some(first)=seen.get(text){
            m["content"]=Value::String(format!("[Identical reference in message {first}]"));
            removed+=1;
        }else{seen.insert(text.to_string(),index+1);}
    }
    Ok(json!({"messages":messages,"references":removed,"compressed":true}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn preview_keeps_instructions_and_tool_pairs(){
        let r=json!({"role":"user","content":"a".repeat(120),"reference_only":true});
        let input=json!({"messages":[{"role":"system","content":"keep"},r,r,{"role":"assistant","tool_calls":[{"id":"a"}]},{"role":"tool","tool_call_id":"a","content":"error"}]});
        let out=preview(&input).unwrap();
        assert_eq!(out["references"],1);
        for i in [0,1,3,4]{assert_eq!(input["messages"][i],out["messages"][i])}
        assert!(preview(&out).is_err());
        assert_eq!(summary(Some(&json!({"prompt":90,"cached":45})),100)["reuse"],0.5)
    }
}
