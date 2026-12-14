"""Isolated test-pattern rehearsal. No listening ports or external destinations."""
import argparse, csv, json, statistics, subprocess, time, sys, tempfile, pathlib

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--binary",default="target/release/lz-streamer")
    parser.add_argument("--hours",type=float,default=72)
    parser.add_argument("--profile",choices=["1080p50","2160p25"],required=True)
    parser.add_argument("--mode",choices=["balanced","broadcast","realtime"],default="balanced")
    parser.add_argument("--out",required=True)
    args=parser.parse_args()
    height,fps=map(int,args.profile.split("p"))
    config={"encoder":{"input":{"kind":"test"},"video":{"width":height*16//9,"height":height,"fps":fps,"bitrate_kbps":17000 if height==1080 else 42000,"gop_ms":2000},
                       "rtmp":{"local_test":True,"enabled":True,"skip_srt":True,"latency":args.mode}}}
    columns=["uptime_s","fps","frames","bitrate_kbps","internal_ms","encoder_ms","audio_lead_ms","queue_ms","limit_ms","dropped","retries","signal","state","cpu_percent","rss_kb"]
    with open(args.out,"x",newline="") as out, tempfile.TemporaryDirectory() as work:
        writer=csv.DictWriter(out,columns,extrasaction="ignore")
        writer.writeheader()
        p=subprocess.Popen([str(pathlib.Path(args.binary).resolve()),"channel","--config","-"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,cwd=work)
        frames=[];elapsed=[];failure=False
        try:
            print(json.dumps(config),file=p.stdin,flush=True)
            for raw in p.stdout:
                if not raw.startswith("{"): continue
                msg=json.loads(raw)
                if msg.get("type")=="fatal":raise RuntimeError("Encoder failed")
                if msg.get("type")!="status" or not msg.get("live"): continue
                row={**msg,**msg["live"][0]}
                if sys.platform!="win32" and len(frames)%10==0:
                    try:
                        row["cpu_percent"],row["rss_kb"]=subprocess.check_output(["ps","-o","%cpu=,rss=","-p",str(p.pid)],stderr=subprocess.DEVNULL,text=True).split()
                    except (OSError,ValueError,subprocess.CalledProcessError): pass
                writer.writerow(row);out.flush()
                if row["uptime_s"]>=5:
                    frames.append(row["fps"])
                    if row.get("internal_ms") is not None:elapsed.append(row["internal_ms"])
                    failure |= bool(row["dropped"] or row["retries"] or row["signal"]=="lost")
                if row["uptime_s"]>=args.hours*3600:break
            else:raise RuntimeError("Unexpected end of encoder output")
        finally:
            if p.poll() is None:
                print('{"cmd":"stop"}',file=p.stdin,flush=True)
                try:p.wait(10)
                except subprocess.TimeoutExpired:p.kill();p.wait();failure=True
        if not frames or not elapsed: raise RuntimeError("No samples after warm-up")
        mean=statistics.mean(frames)
        print(args.profile,args.mode,len(frames),"samples",round(mean,2),"fps",statistics.median(elapsed),"ms median")
        if failure or mean<fps*0.98 or p.returncode:sys.exit(1)
if __name__=="__main__":main()
