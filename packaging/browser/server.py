"""Loopback-only browser bridge to the RigRune CLI."""
import argparse
import json
import os
import re
import secrets
import subprocess
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

os.umask(0o077)
parser = argparse.ArgumentParser(description="Start a private RigRune session on this laptop.")
parser.add_argument("--read-only", action="store_true", help="Block local changes")
parser.add_argument("--no-open", action="store_true", help="Only print the private link")
args = parser.parse_args()
root = Path(__file__).resolve().parent
web = root / "web"
session = secrets.token_hex(32)
reads = set("preferences versions usage accounts scan inspect digests search browse outcome pack export".split())
writes = set("setpreferences upgrade signin accountaction batch configure edit deleteresources expire import install merge refresh restore save switch update external".split())
types = {".js":"text/javascript", ".css":"text/css", ".svg":"image/svg+xml", ".png":"image/png", ".woff2":"font/woff2"}
index = (web / "index.html").read_text().replace("<title>RigRune</title>", "<title>RigRune · " + ("Read only" if args.read_only else "Live local test") + '</title><script src="/local.js"></script>')
bridge = """
(() => {
  if(location.hash) {
    sessionStorage.setItem('rigruneSession',location.hash.substring(1))
    history.replaceState(null,'','/')
  }
  const key=sessionStorage.getItem('rigruneSession')
  window.__TAURI_INTERNALS__={invoke:async(cmd,params)=>{
    if(cmd!=='library')throw Error('Unsupported command.')
    const response=await fetch('/library',{method:'POST',headers:{'Content-Type':'application/json','X-RigRune':key||''},body:JSON.stringify({...params.request,_host:params.host,_identity:params.identity})})
    const result=await response.json()
    if(!response.ok)throw Error(result.message||'Request failed')
    return result
  }}
})()
"""
class Browser(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass
    def send(self,body,mime="application/json",status=200):
        if isinstance(body,str):
            body=body.encode()
        self.send_response(status)
        for k,v in {
            "Content-Type":mime,
            "Content-Length":str(len(body)),
            "Cache-Control":"no-store",
            "X-Content-Type-Options":"nosniff",
            "Cross-Origin-Resource-Policy":"same-origin",
            "Referrer-Policy":"no-referrer",
            "Content-Security-Policy":"default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; object-src 'none'; base-uri 'none'; form-action 'none'"
        }.items():
            self.send_header(k,v)
        try:
            self.end_headers()
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            # The page closed or reloaded before the answer arrived.
            self.close_connection=True
    def fail(self,msg,status=400):
        self.send(json.dumps({"message":msg}),status=status)
    def do_GET(self):
        if self.headers.get("Host")!=authority:
            return self.fail("Local requests only",403)
        path=urlsplit(self.path).path
        if path=="/":
            return self.send(index,"text/html; charset=utf-8")
        if path=="/local.js":
            return self.send(bridge,"text/javascript")
        if re.fullmatch(r"/assets/[\w.-]+",path):
            file=web/path[1:]
            if file.suffix in types and file.is_file() and not file.is_symlink():
                return self.send(file.read_bytes(),types[file.suffix])
        self.fail("Unknown asset",404)
    def do_POST(self):
        if (self.path!="/library" or self.headers.get("Host")!=authority or
            self.headers.get("Origin")!="http://"+authority or
            self.headers.get("Content-Type")!="application/json" or
            not secrets.compare_digest(self.headers.get("X-RigRune","").encode(),session.encode())):
            return self.fail("Use the private link from the running terminal.",403)
        try:
            length=int(self.headers.get("Content-Length",0))
            if not 0<length<=16_000_000:
                return self.fail("Request size invalid",413)
            request=json.loads(self.rfile.read(length))
            if not isinstance(request,dict) or not isinstance(request.get("action"),str):
                return self.fail("Invalid request")
            action=request["action"]
            if action not in reads and (args.read_only or action not in writes):
                return self.fail("Action unavailable in this session.",403)
            command=[str(root/"rigrune")]
            host=request.pop("_host",None)
            identity=request.pop("_identity",None)
            if host is not None:
                if not isinstance(host,str) or not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]{0,252}",host):
                    return self.fail("Invalid SSH alias")
                command.extend(["--ssh",host])
                if identity is not None:
                    if not isinstance(identity,str) or not re.fullmatch(r"[a-fA-F0-9]{64}",identity):
                        return self.fail("Invalid host identity")
                    command.extend(["--identity",identity])
            result=subprocess.run([*command,"request"],cwd=Path.home(),
                input=json.dumps(request).encode(),capture_output=True,timeout=315 if action=="upgrade" else 120)
            if result.returncode:
                return self.fail(result.stderr.decode(errors="replace").strip()[:500] or "Request failed")
            if args.read_only and action=="versions":
                data=json.loads(result.stdout)
                for item in data.get("versions",[]):
                    item["readOnly"]=True
                return self.send(json.dumps(data))
            self.send(result.stdout)
        except (ValueError, OSError, subprocess.TimeoutExpired):
            self.fail("Could not complete this local request.")
with ThreadingHTTPServer(("127.0.0.1",0),Browser) as server:
    authority="127.0.0.1:"+str(server.server_port)
    url="http://"+authority+"/#"+session
    print("READ ONLY" if args.read_only else "LIVE. Changes affect this laptop.")
    print("Keep this terminal open. Press Ctrl+C to stop. Do not share this link.")
    print(url,flush=True)
    if not args.no_open:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
