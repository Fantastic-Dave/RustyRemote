"""Stand-ins for both servers with N torrents, to look at the app and to measure it."""
import http.server, json, random, sys, time, urllib.parse, hashlib, threading
N=int(sys.argv[2]) if len(sys.argv)>2 else 40; kind=sys.argv[1]; port=8080 if kind=='q' else 9091
R=random.Random(7)
W="Ubuntu 26.10 Desktop amd64.iso|Fedora Workstation Live 45 x86_64|Debian 14.2 netinst arm64|Arch Linux 2026.12.01|Blender Open Movies Collection 4K|LibreOffice 26.8 Windows x64|Big Buck Bunny 2160p 60fps|Sintel Director's Cut with Commentary and Extra Material (2010) [1080p]|Raspberry Pi OS Lite 64-bit|Kali Linux 2026.4 Installer|Project Gutenberg English Library, December 2026|Tears of Steel 4K HDR|OpenStreetMap Planet 2026-12|Internet Archive Jazz 78s, volume 12|Wikipedia EN all maxi 2026-11.zim|NixOS 26.11 GNOME|Cosmos Laundromat|Creative Commons Radio Sessions|FreeBSD 15.1 RELEASE|Linux Mint 23 Cinnamon".split('|')
T=[]
for i in range(N):
    st=R.choice(['downloading','downloading','uploading','stalledUP','stalledUP','stoppedDL','stoppedUP','queuedDL','stalledDL','checkingDL','metaDL','error','uploading'])
    if i<4: st=['downloading','uploading','downloading','stalledUP'][i]
    done=st.endswith('UP') or st=='uploading'; size=R.randint(200<<20,60<<30); p=1.0 if done else R.random()*.98
    T.append(dict(hash=hashlib.sha1(str(i).encode()).hexdigest(),name=W[i%len(W)]+('' if i<len(W) else f' part {i//len(W)}'),state=st,progress=0 if st=='metaDL' else p,size=0 if st=='metaDL' else size,amount_left=int(size*(1-p)),downloaded=int(size*p),uploaded=int(size*R.random()*3),ratio=R.random()*3,dlspeed=R.randint(1<<18,30<<20) if st=='downloading' else 0,upspeed=R.randint(1<<14,6<<20) if st in('uploading','downloading') else 0,eta=R.randint(60,90000) if st=='downloading' else 8640000,num_seeds=R.randint(0,50),num_complete=R.randint(50,900),num_leechs=R.randint(0,30),num_incomplete=R.randint(0,200),category=R.choice(['','linux','linux','films','music']),tags=R.choice(['','','keep','keep, public']),tracker=R.choice(['https://tracker.ubuntu.example/announce','udp://open.example.org:1337','']),added_on=1798000000-i*7000,completion_on=1798000500 if done else 0,last_activity=1798180000,save_path='/downloads/',priority=0,dl_limit=0,up_limit=0,seq_dl=False,f_l_piece_prio=False,super_seeding=False,force_start=False,auto_tmm=False,private=False))
rid=0; slow=False
def state(): return dict(dl_info_speed=sum(t['dlspeed'] for t in T),up_info_speed=sum(t['upspeed'] for t in T),dl_info_data=48<<30,up_info_data=91<<30,alltime_dl=9<<40,alltime_ul=21<<40,dl_rate_limit=0,up_rate_limit=0,use_alt_speed_limits=slow,free_space_on_disk=3<<40,dht_nodes=371,connection_status='connected',queueing=True)
def files(): return [dict(index=i,name=f"{T[0]['name']}/{n}",size=s,progress=p,priority=q) for i,(n,s,p,q) in enumerate([('disk/ubuntu.iso',5<<30,.62,6),('disk/ubuntu.manifest',72000,1,1),('SHA256SUMS',210,1,1),('extras/release-notes.pdf',4<<20,.4,0),('extras/wallpapers/mountain.jpg',9<<20,.0,1)])]
class H(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(s,*a): pass
    def out(s,x,code=200,h=()):
        b=(x if isinstance(x,str) else json.dumps(x)).encode(); s.send_response(code); [s.send_header(*k) for k in h]; s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
    def do_GET(s): s.go('')
    def do_POST(s): s.go(s.rfile.read(int(s.headers.get('Content-Length',0))).decode('latin1'))
    def go(s,body):
        global rid,slow
        if kind=='t': return s.rpc(body)
        u=urllib.parse.urlparse(s.path); q=dict(urllib.parse.parse_qsl(u.query or body)); p=u.path.replace('/api/v2/','')
        if p=='auth/login': return s.out('Ok.',h=[('Set-Cookie','SID=abc; path=/')]) if q.get('password')!='wrong' else s.out('Fails.')
        if p=='app/webapiVersion': return s.out('2.16.2')
        if p=='app/version': return s.out('v5.3.2')
        if p=='sync/maindata':
            full=q.get('rid','0')=='0'; rid+=1
            if full: return s.out(dict(rid=rid,full_update=True,torrents={t['hash']:{k:v for k,v in t.items() if k!='hash'} for t in T},categories={'linux':dict(name='linux',savePath='/downloads/linux'),'films':dict(name='films',savePath=''),'music':dict(name='music',savePath='')},tags=['keep','public'],server_state=state()))
            d={}
            for t in T:
                if t['dlspeed'] or t['upspeed']:
                    c={}
                    if t['dlspeed']: t['dlspeed']=max(1000,int(t['dlspeed']*R.uniform(.9,1.1))); t['downloaded']+=t['dlspeed']; t['amount_left']=max(1,t['amount_left']-t['dlspeed']); t['progress']=1-t['amount_left']/t['size']; c.update({k:t[k] for k in('dlspeed','downloaded','amount_left','progress')})
                    if t['upspeed']: t['upspeed']=max(1000,int(t['upspeed']*R.uniform(.9,1.1))); t['uploaded']+=t['upspeed']; c.update({k:t[k] for k in('upspeed','uploaded')})
                    d[t['hash']]=c
            return s.out(dict(rid=rid,torrents=d,server_state=state()))
        if p=='transfer/speedLimitsMode': return s.out('1' if slow else '0')
        if p=='transfer/toggleSpeedLimitsMode': slow=not slow; return s.out('')
        if p=='torrents/properties': return s.out(dict(save_path='/downloads/linux',total_size=5<<30,pieces_num=2560,piece_size=2<<20,pieces_have=1600,total_downloaded=3<<30,total_downloaded_session=1<<30,total_uploaded=9<<30,total_uploaded_session=2<<30,share_ratio=1.8,dl_speed_avg=4<<20,up_speed_avg=1<<20,dl_limit=-1,up_limit=-1,seeds=42,seeds_total=812,peers=9,peers_total=77,nb_connections=51,nb_connections_limit=100,time_elapsed=8000,seeding_time=0,reannounce=1200,addition_date=1798000000,completion_date=-1,last_seen=1798180000,creation_date=1797000000,created_by='mktorrent 1.1',comment='Ubuntu CD releases.ubuntu.com',infohash_v1=q.get('hash','')))
        if p=='torrents/pieceStates': return s.out([2 if R.random()<.62 else 1 if R.random()<.02 else 0 for _ in range(2560)])
        if p=='torrents/files': return s.out(files())
        if p=='torrents/trackers': return s.out([dict(url='** [DHT] **',tier=-1,status=2,msg='',num_seeds=0,num_leeches=0,num_peers=0),dict(url='https://tracker.ubuntu.example/announce',tier=0,status=2,msg='',num_seeds=812,num_leeches=77,num_peers=50),dict(url='udp://open.example.org:1337/announce',tier=1,status=4,msg='Connection timed out',num_seeds=-1,num_leeches=-1,num_peers=0)])
        if p=='torrents/webseeds': return s.out([])
        if p=='sync/torrentPeers': return s.out(dict(peers={f'203.0.113.{i}:51413':dict(client=R.choice(['qBittorrent/5.3.2','Transmission 4.1.5','libtorrent 2.0']),flags='D H E',country=R.choice(['Germany','France','Japan']),progress=R.random(),dl_speed=R.randint(0,3<<20),up_speed=R.randint(0,1<<19),downloaded=1<<28,uploaded=1<<22) for i in range(12)}))
        if p=='app/preferences': return s.out(PREFS)
        if p=='torrents/categories': return s.out({'linux':dict(name='linux',savePath='/downloads/linux'),'films':dict(name='films',savePath='')})
        if p=='rss/items': return s.out({'News':{'Ubuntu':dict(uid='{1}',url='https://ubuntu.example/rss',title='Ubuntu releases',articles=[dict(id='1',title='Ubuntu 26.10 released',date='24 Dec 2026',link='https://x.example',description='<b>Out now</b>')])},'Arch':dict(uid='{2}',url='https://arch.example/rss',title='Arch Linux',articles=[])})
        if p=='rss/rules': return s.out({'New Ubuntu':dict(enabled=True,mustContain='Ubuntu',mustNotContain='beta',affectedFeeds=['https://ubuntu.example/rss'],torrentParams={})})
        if p=='log/main': return s.out([dict(id=i,message=m,timestamp=1798180000+i,type=t) for i,(m,t) in enumerate([('qBittorrent v5.3.2 started.',1),('Trying to listen on the following list of IP addresses: "0.0.0.0:6881"',2),('File error alert. Torrent: "Arch Linux". Reason: no space left on device',8),('UPnP/NAT-PMP port mapping failed.',4)]) if i>int(q.get('last_known_id',-1))])
        if p=='transfer/info': return s.out(state())
        s.out('')
    def rpc(s,body):
        if s.headers.get('X-Transmission-Session-Id')!='x': return s.out('',409,[('X-Transmission-Session-Id','x'),('X-Transmission-Rpc-Version','6.0.1')])
        r=json.loads(body); m=r['method']; a=r.get('params',{}); o={}
        if m=='session_get': o=dict(rpc_version=19,version='4.1.5 (abc)',download_dir='/data',alt_speed_enabled=False,speed_limit_down=100,speed_limit_down_enabled=False,speed_limit_up=100,speed_limit_up_enabled=False,peer_port=51413,encryption='preferred',alt_speed_time_begin=540)
        elif m=='session_stats': o=dict(download_speed=sum(t['dlspeed'] for t in T),upload_speed=sum(t['upspeed'] for t in T),torrent_count=len(T),current_stats=dict(downloaded_bytes=1<<30,uploaded_bytes=2<<30),cumulative_stats=dict(downloaded_bytes=1<<40,uploaded_bytes=2<<40))
        elif m=='free_space': o=dict(size_bytes=1<<40)
        elif m=='torrent_get':
            sm=dict(downloading=4,uploading=6,stalledUP=6,stoppedDL=0,stoppedUP=0,queuedDL=3,stalledDL=4,checkingDL=2,metaDL=4,error=0); f=a['fields']; rows=[f]
            for i,t in enumerate(T):
                if a.get('ids')=='recently_active' and not(t['dlspeed'] or t['upspeed']): continue
                d=dict(id=i+1,hash_string=t['hash'],name=t['name'],status=sm[t['state']],error=3 if t['state']=='error' else 0,error_string='No space left on device' if t['state']=='error' else '',percent_done=t['progress'],metadata_percent_complete=0 if t['state']=='metaDL' else 1,recheck_progress=.3,size_when_done=t['size'],left_until_done=t['amount_left'] if t['progress']<1 else 0,downloaded_ever=t['downloaded'],uploaded_ever=t['uploaded'],upload_ratio=t['ratio'],rate_download=t['dlspeed'],rate_upload=t['upspeed'],eta=t['eta'] if t['eta']<8640000 else -1,done_date=0,activity_date=0,peers_sending_to_us=3,peers_getting_from_us=2,queue_position=i,added_date=t['added_on'],download_dir='/data',labels=[x for x in t['tags'].split(', ') if x],trackers=[dict(announce=t['tracker'])],is_private=False,download_limit=0,download_limited=False,upload_limit=0,upload_limited=False,bandwidth_priority=0)
                rows.append([d.get(k) for k in f])
            o=dict(torrents=rows)
        s.out(dict(jsonrpc='2.0',id=1,result=o))
PREFS=dict(save_path='/downloads',temp_path_enabled=False,temp_path='/tmp',add_stopped_enabled=False,torrent_content_layout='Original',dl_limit=0,up_limit=1048576,alt_dl_limit=1048576,alt_up_limit=524288,scheduler_enabled=False,schedule_from_hour=8,schedule_from_min=0,listen_port=6881,upnp=True,max_connec=500,dht=True,pex=True,lsd=True,encryption=0,proxy_type='None',proxy_ip='',proxy_port=8080,proxy_username='',web_ui_port=8080,web_ui_username='admin',queueing_enabled=True,max_active_downloads=3,max_ratio_enabled=False,max_ratio=-1,async_io_threads=10,rss_processing_enabled=True,scan_dirs={})
class S(http.server.ThreadingHTTPServer): daemon_threads=True
S(('0.0.0.0',port),H).serve_forever()
