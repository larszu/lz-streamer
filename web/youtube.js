;(() => {
  const panel=$('#yt-account'), status=$('#yt-account-status'), events=$('#yt-events'), streams=$('#yt-streams');
  let list=[], timer, chatId, page, nextChat=0, failures=0, pending=false, history=[];
  const request=(action,body={})=>api('POST','/api/youtube',{action,...body});
  const option=(item)=>new Option(item.snippet.title,item.id);
  function selectEvent(){
    const item=list.find(e=>e.id===events.value), watch=$('#yt-watch');
    watch.hidden=!item;
    if(item) watch.href='https://www.youtube.com/watch?v='+encodeURIComponent(item.id);
    $('#yt-title').value=item?.snippet.title || '';
    $('#yt-description').value=item?.snippet.description || '';
    $('#yt-privacy').value=item?.status.privacyStatus || 'private';
    $('#yt-kids').value=item?.status.selfDeclaredMadeForKids==null?'':item.status.selfDeclaredMadeForKids?'yes':'no';
    const date=new Date(item?.snippet.scheduledStartTime || Date.now()+600000);
    if(Number.isFinite(+date)) $('#yt-time').value=new Date(+date-date.getTimezoneOffset()*60000).toISOString().slice(0,16);
    streams.value=item?.contentDetails.boundStreamId || '';
    $('#yt-health').textContent='';
    $('#yt-messages').replaceChildren();
    history=[]; chatId=page=null; nextChat=0; failures=0;
    clearTimeout(timer);
    if(item)timer=setTimeout(pollHealth,500);
  }
  async function pollHealth(){
    const event=events.value;
    if(!panel.open || panel.hidden || !event)return;
    try{
      if(pending || document.hidden)return;
      const h=await request('health',{event});
      if(event!==events.value)return;
      const health=h.stream?.healthStatus;
      $('#yt-health').textContent=['YouTube · '+h.status,h.stream?.streamStatus||'Kein Stream zugeordnet',health?.status,
        h.format_ok===false?'Auflösung oder Bildrate weicht vom Stream-Key ab':null,h.matching===false?'Lokaler Stream-Key weicht ab':null,...(health?.configurationIssues||[]).map(i=>i.description||i.reason),
        (h.viewers??'–')+' Zuschauer',(h.likes??'–')+' Likes'].filter(Boolean).join(' · ');
      history.push([new Date().toISOString(),h.viewers,h.likes]); if(history.length>5000)history.shift();
      failures=0;
      if(h.chat && $('#yt-chat').open && Date.now()>=nextChat){
        if(h.chat!==chatId){chatId=h.chat;page=null;}
        const r=await request('chat',{chat:chatId,page});
        if(event!==events.value)return;
        page=r.nextPageToken;nextChat=Date.now()+(r.pollingIntervalMillis||10000);
        const box=$('#yt-messages');
        for(const m of r.items||[]){
          const li=document.createElement('li');
          li.textContent=m.authorDetails.displayName+' · '+m.snippet.displayMessage;
          box.append(li);if(box.children.length>100) box.firstChild.remove();
        }
      }
    }catch(e){++failures;$('#yt-health').textContent=e.message;}
    finally{if(event===events.value && panel.open) timer=setTimeout(pollHealth,Math.min(300000,30000*2**failures));}
  }
  async function refresh(event=events.value,stream){
    const session=await request('session');
    $('#yt-connected').hidden=!session.connected;
    $('[data-yt="unlink"]').hidden=!session.connected;
    status.textContent=session.available?'Konto im Systembrowser auswählen.':'Optionaler Desktop-Zugang fehlt. LZS_YOUTUBE_CLIENT auf die Google-Client-JSON setzen. Manuelle Keys funktionieren weiterhin.';
    if(!session.connected)return;
    const channel=(await request('channel')).items?.[0];
    status.textContent=channel?.snippet.title || 'Kein Kanal gefunden';
    list=(await request('events')).items || [];
    events.replaceChildren(new Option('Event auswählen',''),...list.map(option));
    streams.replaceChildren(new Option('Key auswählen',''),...((await request('streams')).items||[]).map(option));
    events.value=event;selectEvent();if(stream)streams.value=stream;
  }
  async function run(action){
    if(pending)return;
    pending=true;
    try{
      if(action==='refresh')return await refresh();
      if(action==='csv'){
        const a=document.createElement('a');
        a.href=URL.createObjectURL(new Blob(['UTC;Viewers;Likes\n'+history.map(r=>r.join(';')).join('\n')],{type:'text/csv'}));
        a.download='youtube.csv';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000);return;
      }
      const event=events.value,stream=streams.value;
      const state=['testing','live','complete'].includes(action)?action:null;
      const title=$('#yt-title').value.trim(),privacy=$('#yt-privacy').value;
      const subject=['create','newStream'].includes(action)?title:(events.selectedOptions[0]?.text||'YouTube')+' ('+event+')';
      const confirmed=action==='login'||action==='use'||confirm($('[data-yt="'+action+'"]').textContent+' · '+subject+' · '+privacy+'?');
      if(!confirmed)return;
      status.textContent=action==='login'?'Anmeldung im Browser abschließen …':'Bitte warten …';
      const result=await request(state?'transition':action,{event,stream,state,confirmed,title,privacy,description:$('#yt-description').value,
        at:$('#yt-time').value?new Date($('#yt-time').value).toISOString():null,kids:$('#yt-kids').value?$('#yt-kids').value==='yes':null});
      if(['use','bind'].includes(action)){cfg=await api('GET','/api/config');fillForm();loadPreset();}
      await refresh(action==='create'?result.id:action==='delete'?'':event,action==='newStream'?result.id:stream);
    }catch(e){status.textContent=e.message;}finally{pending=false;}
  }
  events.onchange=selectEvent;
  panel.ontoggle=()=>{clearTimeout(timer);if(panel.open)run('refresh');};
  panel.querySelectorAll('[data-yt]').forEach(b=>b.onclick=()=>run(b.dataset.yt));
})();
