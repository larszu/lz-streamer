;(()=>{
  let context,socket,next=0,gain,pan;
  const toggle=$('#listen-toggle'),solo=$('#listen-solo'),route=$('#listen-route'),output=$('#listen-output');
  const stop=()=>{
    if(socket){socket.onclose=null;socket.close();socket=null;}
    context?.close();context=null;toggle.textContent='Abhören starten';
    $('#listen-meters').replaceChildren();next=0;
  };
  window.addEventListener('pagehide',stop);
  toggle.onclick=async()=>{
    if(context){stop();return;}
    try{
      context=new AudioContext();
      await context.resume();
      gain=context.createGain();pan=context.createStereoPanner();
      gain.connect(pan).connect(context.destination);
      output.hidden=!context.setSinkId;
      if(context.setSinkId && navigator.mediaDevices?.enumerateDevices){
        const devices=(await navigator.mediaDevices.enumerateDevices()).filter(d=>d.kind==='audiooutput' && d.deviceId);
        output.replaceChildren(new Option('Standardausgang',''),...devices.map((d,i)=>new Option(d.label||'Gerät '+(i+1),d.deviceId)));
        output.onchange=()=>context.setSinkId(output.value).catch(()=>toast('Ausgabegerät nicht verfügbar'));
      }
      toggle.textContent='Abhören stoppen';
      socket=new WebSocket((location.protocol==='https:'?'wss://':'ws://')+location.host+'/api/listen');
      socket.binaryType='arraybuffer';
      socket.onclose=()=>{stop();toast('Abhören beendet. Freigabe und Eingang prüfen.');};
      socket.onmessage=({data})=>{
        const count=new DataView(data).getUint16(0,true);
        const pcm=new Int16Array(data,2), length=pcm.length/count;
        if(!context||count<1||count>16||!Number.isInteger(length))return;
        if(solo.options.length!==count){
          solo.replaceChildren();$('#listen-meters').replaceChildren();
          for(let i=0;i<count;i++){
            const t=last.config.encoder.audio.tracks.find(t=>t.channels.includes(i+1));
            const name=String(i+1)+(t?.name?' · '+t.name:'');
            solo.add(new Option(name,i));
            const row=document.createElement('label'),meter=document.createElement('meter');
            row.textContent=name;row.append(meter);$('#listen-meters').append(row);
          }
        }
        const buffer=context.createBuffer(1,length,16000),samples=buffer.getChannelData(0);
        const peaks=new Float32Array(count);
        for(let i=0;i<length;i++){
          samples[i]=pcm[i*count+Number(solo.value)]/32768;
          for(let c=0;c<count;c++)peaks[c]=Math.max(peaks[c],Math.abs(pcm[i*count+c]/32768));
        }
        $$('#listen-meters meter').forEach((el,i)=>el.value=peaks[i]);
        if(next>context.currentTime+0.5)return;
        pan.pan.value=Number(route.value);gain.gain.value=Number($('#listen-level').value);
        const source=context.createBufferSource();source.buffer=buffer;source.connect(gain);
        if(next<context.currentTime)next=context.currentTime+0.14;
        source.start(next);next+=buffer.duration;
      };
    }catch{stop();toast('Browser-Audio nicht verfügbar');}
  };
})();
