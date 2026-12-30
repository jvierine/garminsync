using Toybox.Lang;
using Toybox.Application.Storage as Store;
using Toybox.Communications as Net;
using Toybox.Timer;
using Toybox.Time;
using Toybox.WatchUi as Ui;
using Toybox.Graphics as G;
using Toybox.Position;
using Toybox.System;
using Toybox.StringUtil as Codec;
using Toybox.Math;

function vectorMap() { return true; }
function tileId(i) { return Rez.Drawables.LauncherIcon; }
function credit() { return "pikos.org/tilerun"; }
function makeAtlas() {
    var a=[], b=[];
    for (var i=0;i<96;i++) {
        a.add("000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000");
        if (i<12) { b.add("000000000000"); }
    }
    return [[0],[0],[a],[b],48.0,48.0];
}

class CloudRun extends TileRun {
    function initialize() { TileRun.initialize(); }
    function getInitialView() {
        screen=new CloudMap();
        return [screen,new CloudKeys(screen)];
    }
}

class CloudMap extends RunMap {
    var sport="run",offline=false,pinned=false,planning=false,waitGPS=false;
    var path,spots,terrain=0,terrainReady=false,layerPage=0,layerTries=0,layerTag="";
    var contourPage=0,contourTries=0,contourReady=false,contourPartial=false,contourTag="";
    function wantsContours(){return sport.equals("ski") && !contourReady && contourTries<8;}
    var mapSide=96,mapId=null;
    function border(){return mapSide==768 ? 0 : (96-mapSide)/2;}
    function insideTile(id,side) {
        var edge=border()*side/96;
        return id%side>=edge && id%side<side-edge && id/side>=edge && id/side<side-edge;
    }
    var blank=false,requestedAt=0;
    var world=null,fetchWorld=false,localHistory=false;
    var gridReceipt=null,gridBig=null,gridMini=null;
    var lastFix=null,recentering=false;
    var lastMove=0,needGrid=false,planData;
    var used=0,scan=0,full=false,limited=false,reporting=false;
    // Measure cached base64 payloads, including stale tiles. Leave room for
    // metadata, the grid, routes and queued activities in the app quota.
    function payload(key) {
        var entry=Store.getValue(key) as Lang.Array or Null;
        return entry==null ? 0 : entry[entry.size()-1].length();
    }
    function measure() as Void {
        for (var j=0;j<12;j++) {
            if (sport.equals("ski")) {used+=payload("c"+scan);}
            used+=payload("v"+scan)+payload("h"+scan);
            if (!sport.equals("run")) {
                used+=payload("h"+(scan+144))+payload("h"+(scan+288))+payload("h"+(scan+432));
            }
            scan++;
        }
        if (scan<144) { timer.start(method(:measure),75,false); }
        else { sync(); }
    }
    // Release superseded map payloads in small batches before downloading
    // replacements. Never touch the activity queue or pairing credentials.
    var clearing=144;
    function releaseMapKey(key) {
        var len=payload(key);
        if (len>0) {Store.deleteValue(key);used-=len;}
    }
    function clearOldMap() as Void {
        for (var i=0;i<8;i++) {
            if (!roads) {releaseMapKey("v"+clearing);}
            if (!contourReady) {releaseMapKey("c"+clearing);}
            if (!terrainReady || terrain==0) {
                for (var j=0;j<4;j++) {releaseMapKey("h"+(clearing+j*144));}
            }
            clearing++;
        }
        if (clearing<144) {timer.start(method(:clearOldMap),60,false);}
        else {cacheArea=-1;sync();}
    }
    // FR55 stores the packed local grid plus at most 16 road tiles.
    // Each tile is capped at 6,000 encoded bytes by the map worker.
    const LOCAL_ONLY=PROFILE_LIMIT==131072;
    function storageLeft() { return PROFILE_LIMIT-used-(LOCAL_ONLY ? 32768 : (PROFILE_LIMIT<=262144 ? 49152 : 131072))-queue.size()*16-(world==null ? 0 : world.usedBytes()); }
    function cache(key,entry) {
        var diff=entry[entry.size()-1].length()-payload(key);
        if (diff>0 && diff>storageLeft()) { full=true;return false; }
        Store.setValue(key,entry);
        used+=diff;
        return true;
    }
    const SMALL=PROFILE_LIMIT<=262144;
    var lowRam=false;
    function targetsOnly() {return SMALL && (!roads || lowRam);}
    function tilesFallback() {return targetsOnly() && ready && (tries>=6 || lowRam);}
    function checkBuffer(dc) {
        // Allow for a four-bit canvas and reserve 20 KiB for fixes and sync.
        if (roads && !lowRam) {
            var bytes=canvas==null ? (dc.getWidth()+2*PAN_PAD)*(dc.getHeight()*237/390+13+2*PAN_PAD)/2 : 0;
            if (System.getSystemStats().freeMemory<bytes+20480) {lowRam=true;}
        }
        if (targetsOnly() && canvas!=null) {
            canvas=null; cacheArea=-1; pending=[]; remaining=0; data=null;
        }
    }
    function warning() {
        if (tilesFallback()) {return "Tiles only";}
        if (full) {return "Storage full";}
        if (contourPartial || contourTries>=8 || limited || tries>=6 || (terrain!=0 && !terrainReady && layerTries>=8)) {return "Partial map";}
        return null;
    }
    function space() {
        return full ? "Storage full" : "~"+(storageLeft()/1048576.0).format("%.1f")+" MiB left";
    }
    function report() {
        if (token!=null && code==null && !busy && !offline) {send("report",{});}
    }
    function sameTerrain() { return layerTag.equals("vec-"+terrain.toString()+"-"+atlas[0][0]+"-"+atlas[1][0]+sizeTag()); }
    function sizeTag(){return mapSide==96 ? "" : "-"+mapSide;}
    function resetPages() {
        contourPage=0;contourTries=0;contourPartial=false;page=0;tries=0;layerPage=0;layerTries=0;terrainReady=false;roads=false;
    }
    function restorePlan(p) {
        pinned=p["pinned"]==true;
        mapId=p["mapId"];
        mapSide=p["side"]==768 ? 768 : (p["side"]==32 ? 32 : (p["side"]==64 ? 64 : 96));
        path=p["path"];spots=p["spots"];terrain=p["terrain"];
        if (terrain==null) {terrain=0;}
    }
    var timer,token,code,phase="Connecting",busy=false,ready=false;
    var queue=[],batch=0,rx,ry,page=0,tries=0,roads=false;
    // Each entry is [UTC start, remaining keys, acknowledged keys].
    // A zero start denotes legacy coverage with no activity boundary.
    var runs=[], started=0, revisits={};
    function visit() {
        RunMap.visit();
        if (meters<=0) {return;}
        var i=x.toNumber(), j=y.toNumber(), inset=MARGIN_METERS/meters;
        for (var side=1;side<=8;side*=8) {
            var a=i/side*side, b=j/side*side;
            var id=(side==8 ? "p" : "")+key(a,b);
            if (!fresh.hasKey(id) && gap(x,a,side,inset)==0 && gap(y,b,side,inset)==0) {
                revisits[id]=true;
            }
        }
    }
    // Bounded replay trace in E5 degrees. Thin older samples in place on
    // long runs, keeping the same sampling interval for subsequent fixes.
    var trace=[],stride=5,lastSample=null,tailLat=null,tailLon=null;
    function sampleRun(ll,now) {
        tailLat=(ll[0]*100000.0d).toNumber();
        tailLon=(ll[1]*100000.0d).toNumber();
        if (lastSample!=null && now-lastSample<stride*1000) {return;}
        if (trace.size()>=480) {
            var half=[];
            for (var k=0;k<trace.size();k+=4) {half.add(trace[k]);half.add(trace[k+1]);}
            trace=half;
            stride*=2;
        }
        trace.add(tailLat);trace.add(tailLon);
        lastSample=now;
    }
    function packet(run) {
        var data={"keys"=>queue.slice(0,batch),"started"=>run[0],"offset"=>run[2],"last"=>batch==run[1]};
        if (batch==run[1] && run.size()>3) {
            data["metres"]=run[3];
            data["track"]=Store.getValue("trace"+run[0]);
        }
        return data;
    }
    // Multiple offline activities can exceed one Object Store value.
    function saveQueue() {
        var prev=Store.getValue("pendingCount") as Lang.Number or Null;
        var n=0;
        for (var start=0;start<queue.size();start+=100) {
            var stop=start+100;
            Store.setValue("pending"+n,queue.slice(start,stop>queue.size() ? queue.size() : stop));
            n++;
        }
        Store.setValue("pendingRuns",runs);
        Store.setValue("pendingCount",n);
        Store.deleteValue("queue");
        if (prev!=null) {
            for (var j=n;j<prev;j++) { Store.deleteValue("pending"+j); }
        }
    }
    function initialize() {
        RunMap.initialize();
        if (sport.equals("run")) {world=new WorldCache();}
        token=Store.getValue("token");
        code=Store.getValue("code");
        var q=Store.getValue("queue") as Lang.Array or Null;
        if (q!=null) { queue=q; }
        var count=Store.getValue("pendingCount") as Lang.Number or Null;
        if (count!=null) {
            queue=[];
            for (var i=0;i<count;i++) {queue.addAll(Store.getValue("pending"+i));}
        }
        var savedRuns=Store.getValue("pendingRuns") as Lang.Array or Null;
        var total=0;
        if (savedRuns!=null) {
            for (var r=0;r<savedRuns.size();r++) {total+=savedRuns[r][1];}
            if (total==queue.size()) {runs=savedRuns;}
        }
        if (queue.size()>0 && runs.size()==0) {runs.add([0,queue.size(),0]);}
        if (sport.equals("ski") && token!=null && code==null) {
            var region=Store.getValue("region") as Lang.Array or Null;
            var plan=Store.getValue("plan");
            if (region!=null && plan!=null) {
                restorePlan(plan);
                var old=Store.getValue("track") as Lang.Array or Null;
                if (old!=null && Store.getValue("track2")!=null) {old.addAll(Store.getValue("track2"));}
                path=old;spots=Store.getValue("spots");
                install(region[0],region[1],atlas[2][0],atlas[3][0]);
            }
        }
        timer=new Timer.Timer();
        timer.start(method(:measure),75,false);
    }
    function send(op,args) {
        fetchWorld=op.equals("world");
        busy=true;requestedAt=System.getTimer();
        args["op"]=op;
        if (LOCAL_ONLY && (op.equals("roads") || op.equals("plan"))) {args["side"]=32;}
        reporting=op.equals("report");
        if (sport.equals("ski")) {
            args["side"]=mapSide;
            if (op.equals("plan")) {args["regional"]=true;}
            if (ready && !blank && mapId!=null && (reporting || args["page"]==0)) {
                args["cached"]={"id"=>mapId,"roads"=>roads ? (limited ? "partial" : "ready") : (tries>=6 ? "failed" : "pending"),
                    "terrain"=>terrain==0 ? "off" : (terrainReady ? "ready" : (layerTries>=8 ? "failed" : "pending")),
                    "contours"=>contourReady ? (contourPartial ? "partial" : "ready") : (contourTries>=8 ? "failed" : "pending")};
            }
        }
        if (reporting && gridReceipt!=null) {args["receipt"]=gridReceipt;}
        if (token!=null) {
            args["token"]=token;
            if (reporting || op.equals("plan") || op.equals("check")) {
                if (!LOCAL_ONLY && world!=null) {args["worldCount"]=world.count();}
                args["report"]={"sport"=>sport,"model"=>"PROFILE_NAME","capacity"=>PROFILE_LIMIT,
                    "used"=>used+(world==null ? 0 : world.usedBytes()),"ram"=>System.getSystemStats().freeMemory,
                    "left"=>storageLeft()>0 ? storageLeft() : 0,
                    "state"=>tilesFallback() ? "tiles" : full ? "full" : (warning()!=null ? "partial" :
                        (ready && roads && !wantsContours() && (terrain==0 || terrainReady) && !blank ? "cached" : "pending"))};
            }
        }
        Net.makeWebRequest("https://pikos.org/tilerun/api/device",args,{
            :method=>Net.HTTP_REQUEST_METHOD_POST,
            :headers=>{"Content-Type"=>Net.REQUEST_CONTENT_TYPE_JSON},
            :responseType=>Net.HTTP_RESPONSE_CONTENT_TYPE_JSON},method(:response));
    }
    function sync() as Void {
        if (clearing<144 || scan<144 || busy || (session!=null && blank && (token==null || code!=null))) { return; }
        timer.stop();
        if (token==null) { send("pair",{}); }
        else if (code!=null) { send("check",{}); }
        else if (runs.size()>0) {
            phase="Sending tiles";
            var run=runs[0];
            batch=run[1]>70 ? 70 : run[1];
            send("push",packet(run));
        } else if (!saved && !planning && (!waitGPS || rx!=null)) {
            planning=true;phase="Checking map";
            var args={"sport"=>sport};
            if (rx!=null) {args["x"]=rx;args["y"]=ry;}
            send("plan",args);
        } else if (sport.equals("ski") && waitGPS && rx==null && !saved) {
            phase="Waiting for GPS";
        } else if (!saved && needGrid) {
            needGrid=false;

            phase="Syncing grid";
            send("pull",{"x"=>planData["x"],"y"=>planData["y"],"packed"=>world!=null});
        } else if (!saved && world!=null && world.version!=null && session==null) {
            send("world",world.request());
        } else if (!saved && ready && terrain!=0 && !terrainReady && layerTries<8) {
            send(terrain==1 ? "vterrain" : "vdem",{"x"=>atlas[0][0],"y"=>atlas[1][0],"page"=>layerPage});
        } else if (!saved && ready && wantsContours()) {
            send("contours",{"x"=>atlas[0][0],"y"=>atlas[1][0],"page"=>contourPage});
        } else if (!saved && ready && !roads && tries<6) {
            send("roads",{"x"=>atlas[0][0],"y"=>atlas[1][0],"page"=>page});
        } else if (ready && !saved && !offline) {report();}
        else if (!ready && !saved) { phase="Waiting for GPS"; }
        Ui.requestUpdate();
    }
    function response(rc as Lang.Number,d as Lang.Dictionary or Lang.String or Lang.ByteArray or Toybox.PersistedContent.Iterator or Null) as Void {
        busy=false;
        if (fetchWorld) {
            fetchWorld=false;
            if (rc==200 && d instanceof Lang.Dictionary && d["status"]!=null && !d["status"].equals("expired")) {
                try {world.accept(d,storageLeft());}
                catch (err) {world.cancel();}
                Ui.requestUpdate();sync();return;
            }
            world.cancel();
        }
        if (reporting) {
            reporting=false;
            if (saved && runs.size()>0) {sync();}
            return;
        }
        try { handle(rc,d); }
        catch (ex instanceof Lang.StorageFullException) {
            full=true;phase="Storage full";report();Ui.requestUpdate();
        }
    }
    function handle(rc,d) {
        if (blank && session!=null && (token==null || code!=null)) { return; }
        if (blank && saved && (token==null || code!=null)) {return;}
        if (rc!=200 || !(d instanceof Lang.Dictionary)) {
            recentering=false;
            if (!ready) { planning=false; }
            phase=saved ? "Queued" : "Offline · retry";
            offline=true;
            if (!saved && !ready && code==null && runs.size()==0 && Store.getValue("region")!=null) {
                var reg=Store.getValue("region") as Lang.Array or Null;
                var rows;
                if (world!=null && reg[2] instanceof Lang.ByteArray) {
                    var cells=world.unpack(reg[2]);rows=cells[0];reg[2]=cells[1];
                } else {
                    rows=Store.getValue("first") as Lang.Array or Null;
                    rows.addAll(Store.getValue("last"));
                }
                var p=Store.getValue("plan");
                if (p!=null) { restorePlan(p);path=Store.getValue("track");
                    if (path!=null && Store.getValue("track2")!=null) {path.addAll(Store.getValue("track2"));}
                    spots=Store.getValue("spots"); }
                planning=true;
                install(reg[0],reg[1],rows,reg[2]);

            }
            if (!saved && !ready && rx!=null) { emptyGrid(); }
            retryMap();
            Ui.requestUpdate();
            return;
        }
        if (saved && runs.size()>0 && !d["status"].equals("saved") && !d["status"].equals("expired")) { sync();return; }
        offline=false;
        var status=d["status"];
        if (!LOCAL_ONLY && world!=null && d["world"]!=null) {world.pending(d["world"]);}
        if (d["code"]!=null) {
            token=d["token"]; code=d["code"];
            Store.setValue("token",token); Store.setValue("code",code);
            phase="Link watch";
            timer.start(method(:sync),5000,false);
        } else if (status.equals("pending")) {
            timer.start(method(:sync),5000,false);
        } else if (status.equals("expired")) {
            var unpaired=code!=null;
            Store.clearValues();
            if (world!=null) {world=new WorldCache();}
            if (unpaired) {saveQueue();}
            token=null; code=null; if (!unpaired) {queue=[];runs=[];} ready=false; planning=false;waitGPS=false;
            phase="Link expired";
        } else if (status.equals("linked")) {
            Store.deleteValue("code"); code=null; sync();
        } else if (status.equals("saved")) {
            if (!LOCAL_ONLY && world!=null) {
                try {world.remember(queue.slice(0,batch));}
                catch (err instanceof Lang.StorageFullException) {full=true;}
            }
            runs[0][1]-=batch;
            runs[0][2]+=batch;
            if (runs[0][1]==0) {
                Store.deleteValue("trace"+runs[0][0]);
                runs=runs.slice(1,runs.size());
            }
            queue=queue.slice(batch,queue.size());
            saveQueue();
            phase="Synced"; sync();
        } else if (status.equals("gps")) {
            waitGPS=true;planning=false;phase="Waiting for GPS";
            sync();
        } else if (status.equals("plan")) {
            waitGPS=false;planData=d;
            needGrid=true;
            sync();
        } else if (status.equals("contours")) {
            if (saved) {sync();return;}
            try {
                for (var ci=0;ci<d["rows"].size();ci++) {
                    var line=d["rows"][ci];
                    if (!cache("c"+line[0],[contourTag,line[1]])) {contourTries=8;break;}
                }
                contourPartial=contourPartial || d["partial"]==true;
                if (contourTries<8) {
                    if (d["more"]) {contourPage++;}
                    else {
                        Store.setValue("contours",[contourTag,contourPartial]);
                        contourReady=true;cacheArea=-1;
                    }
                }
            } catch (err) {full=err instanceof Lang.StorageFullException;contourTries=8;}
            timer.start(method(:sync),250,false);
        } else if (status.equals("terrain")) {
            try {
                for (var k=0;k<d["rows"].size();k++) {
                    var item=d["rows"][k];
                    if (!cache("h"+item[0],[layerTag,item[1]])) {layerTries=8;break;}
                }
                if (layerTries>=8) {terrainReady=false;}
                else if (d["more"]) { layerPage++; }
                else { terrainReady=true;Store.setValue("terrain",layerTag);cacheArea=-1; }
            } catch (err) { full=err instanceof Lang.StorageFullException;layerTries=8; }
            timer.start(method(:sync),250,false);
        } else if (status.equals("ok")) {
            resetPages();full=false;lowRam=false;
            blank=false;restorePlan(planData);
            planData=null;
            Store.deleteValue("region");
            Store.setValue("plan",{"pinned"=>pinned,"terrain"=>terrain,"side"=>mapSide,"mapId"=>mapId});
            if (path!=null) {var split=path.size()<120 ? path.size() : 120;
                Store.setValue("track",path.slice(0,split));Store.setValue("track2",path.slice(split,path.size()));} else {Store.deleteValue("track");}
            if (spots!=null) {Store.setValue("spots",spots);} else {Store.deleteValue("spots");}
            if (world!=null && d["packed"]!=null) {
                var packed=world.decode(d["packed"]);
                var grid=world.unpack(packed);
                d["bits"]=grid[0];d["large"]=grid[1];
                Store.setValue("region",[d["x"],d["y"],packed]);
                Store.deleteValue("first");Store.deleteValue("last");
            } else {
            Store.setValue("first",d["bits"].slice(0,48));
            Store.setValue("last",d["bits"].slice(48,96));
            Store.setValue("region",[d["x"],d["y"],d["large"]]);
            }
            install(d["x"],d["y"],d["bits"],d["large"]);
            gridReceipt=d["receipt"];gridBig=d["bigCount"];gridMini=d["miniCount"];
            if ((PROFILE_LIMIT<=262144 && !roads) || (sport.equals("ski") && (!roads || !contourReady || (terrain!=0 && !terrainReady)))) {
                if (!roads) {Store.deleteValue("roads");}
                if (!contourReady) {Store.deleteValue("contours");}
                if (!terrainReady || terrain==0) {Store.deleteValue("terrain");}
                clearing=0;clearOldMap();
            } else {sync();}
        } else if (status.equals("building")) {
            if (saved) { sync(); return; }
            if (terrain!=0 && !terrainReady && layerTries<8) {
                layerTries++;
                timer.start(method(:sync),4000,false);
            } else if (wantsContours()) {
                contourTries++;
                timer.start(method(:sync),4000,false);
            } else {
                tries++;
                timer.start(method(:sync),15000,false);
            }
        } else if (status.equals("roads")) {
            if (saved) { sync(); return; }
            try {
                for (var i=0;i<d["rows"].size();i++) {
                    var row=d["rows"][i];
                    if (!cache("v"+row[0],[atlas[0][0],atlas[1][0],row[1]])) {tries=6;break;}
                }
                cacheArea=-1;
                limited=limited || d["partial"]==true;
                if (tries>=6) {if (SMALL) {full=false;} report();}
                else if (d["more"]) { page++; timer.start(method(:sync),300,false); }
                else { Store.setValue("roads",[atlas[0][0],atlas[1][0],limited,mapSide]); roads=true;report(); }
            } catch (e) { full=!SMALL && e instanceof Lang.StorageFullException;tries=6;report(); }
        }
        Ui.requestUpdate();
    }
    function install(a,b,rows,parents) {
        atlas=[[a],[b],[rows],[parents],48.0,48.0];
        bits=atlas[2]; large=atlas[3]; cacheArea=-1;
        var reg=Store.getValue("roads") as Lang.Array or Null;
        roads=reg!=null && reg[0]==a && reg[1]==b && (reg.size()>3 ? reg[3]==mapSide : mapSide==96);
        limited=roads && reg.size()>2 && reg[2]==true;
        if (sport.equals("ski")) {
            contourTag="iso1-"+a+"-"+b+sizeTag();
            var stored=Store.getValue("contours") as Lang.Array or Null;
            contourReady=stored!=null && contourTag.equals(stored[0]);
            contourPartial=contourReady && stored[1];
        }
        layerTag="vec-"+terrain.toString()+"-"+a+"-"+b+sizeTag();
        terrainReady=layerTag.equals(Store.getValue("terrain"));
        ready=true; outside=true;lastMove=System.getTimer();
        recentering=false;
        if (sport.equals("run")) {
            area=0; x=48.0; y=48.0;
            target=null; mini=null;
            // An installed map is a preview until GPS puts us on it.
            outside=false;
            if (good && lastFix!=null) {RunMap.updatePosition(lastFix,lastMove);}
        }
    }
    function loadTile(id) {
        if (mapSide<96 && !insideTile(id,12)) {return new [0]b;}
        var entry=Store.getValue("v"+id) as Lang.Array or Null;
        if (entry==null || entry[0]!=atlas[0][0] || entry[1]!=atlas[1][0]) { return new [0]b; }
        return Codec.convertEncodedString(entry[2],{
            :fromRepresentation=>Codec.REPRESENTATION_STRING_BASE64,
            :toRepresentation=>Codec.REPRESENTATION_BYTE_ARRAY});
    }
    function origin(n) {
        var t=n.toNumber()/8*8-48;
        return t<0 ? 0 : (t>130976 ? 130976 : t);
    }
    function retryMap() {
        if (!saved && token!=null && code==null && !busy) {
            planning=false;
            timer.start(method(:sync),30000,false);
        }
    }
    function emptyGrid() {
        if (rx==null) {return;}
        gridReceipt=null;gridBig=null;gridMini=null;
        blank=true;offline=true;planning=true;pinned=false;
        timer.stop();
        var a=makeAtlas();
        mapSide=96;mapId=null;terrain=0;path=null;spots=null;
        localHistory=world!=null && world.windowAt(rx,ry,a[2][0],a[3][0]);
        if (world!=null) {world.recent(rx,ry,a[2][0],a[3][0],queue);}
        install(rx,ry,a[2][0],a[3][0]);
        retryMap();
    }
    function updatePosition(ll,now) {
        if (sport.equals("run") && good && session!=null && session.isRecording()) {sampleRun(ll,now);}
        lastFix=ll;
        if (ready) {
            RunMap.updatePosition(ll,now);
            if (mapSide==768) {
                var gx=(ll[1]+180.0d)*131072.0d/360.0d;
                var gy=(1.0d-Math.ln(Math.tan(0.7853981633974483d+ll[0]*0.008726646259971648d))/3.141592653589793d)*65536.0d;
                x=(gx-atlas[0][0]+336).toFloat()/8.0;
                y=(gy-atlas[1][0]+336).toFloat()/8.0;
                outside=x<0 || y<0 || x>=96 || y>=96;
            }
            if (!LOCAL_ONLY && mapSide<96 && (x<border() || y<border() || x>=96-border() || y>=96-border())) {outside=true;}
        }
        if (!good || saved) {return;}
        // Keep the latest GPS origin for retries without sending on every fix.
        var first=rx==null;
        rx=origin((ll[1]+180.0d)*131072.0d/360.0d);
        ry=origin((1.0d-Math.ln(Math.tan(0.7853981633974483d+ll[0]*0.008726646259971648d))/3.141592653589793d)*65536.0d);
        if (sport.equals("run") && canRunOffline()) {emptyGrid();return;}
        if (busy) {return;}
        if (offline || blank) {
            if (!ready || outside) {emptyGrid();RunMap.updatePosition(ll,now);}
            return;
        }
        if (token==null || code!=null || recentering) {return;}
        var edge=mapSide==32 ? 38 : border()+10;
        var nearEdge=ready && (x<edge || y<edge || x>96-edge || y>96-edge);
        if (ready && (outside || (nearEdge && (first || now-lastMove>60000)))) {
            lastMove=now; planning=false; recentering=true;
            sync();
        } else if ((first || waitGPS) && !planning) {sync();}
    }
    function mapReady() {return ready;}
    function canRunOffline() {
        return session!=null && !ready && good && rx!=null && scan>=144 &&
               (code!=null || offline || (busy && System.getTimer()-requestedAt>6000));
    }
    function toggle() {
        if (saved) { System.exit(); return; }
        if (sport.equals("run")) {
            about=false;
            if (session==null) {started=Time.now().value();}
            RunMap.toggle();
            if (canRunOffline()) {emptyGrid();}
            return;
        }
        if (!ready && good && rx!=null && (code!=null || offline || (busy && System.getTimer()-requestedAt>6000))) {
            emptyGrid();Ui.requestUpdate(); return;
        }
        if (!good && (session==null || !session.isRecording())) {return;}
        if (!ready || (outside && session==null)) {
            if (!busy) {  planning=false; sync(); }
            return;
        }
        RunMap.toggle();
    }
    function finish() {
        if (session==null) { return; }
        RunMap.finish();
        if (saved) {
            var hits=fresh.keys();
            hits.addAll(revisits.keys());
            revisits={};
            if (trace.size()>0 && (trace[trace.size()-2]!=tailLat || trace[trace.size()-1]!=tailLon)) {
                trace.add(tailLat);trace.add(tailLon);
            }
            if (hits.size()>0 || trace.size()>=4) {
                try {Store.setValue("trace"+started,trace);}
                catch (err instanceof Lang.StorageFullException) {full=true;}
                trace=[];
                runs.add([started,hits.size(),0,(savedKm*1000).toNumber()]);
                queue.addAll(hits);
            }
            try {saveQueue();} catch (e instanceof Lang.StorageFullException) {full=true;}
            if (runs.size()>0) { Store.deleteValue("region"); }
            phase=full ? "Storage full" : runs.size()>0 ? "Queued" : "No new tiles";
            if (scan>=144 && clearing>=144 && !busy && token!=null && code==null) { timer.stop();timer.start(method(:sync),300,false); }
        }
    }
    function onUpdate(dc) {
        if (saved || ready || about || session!=null) {
            if (!saved && !about && session==null && sport.equals("run") && outside) {
                dc.setColor(G.COLOR_WHITE,0x061116); dc.clear();
                label(dc,155,G.FONT_SMALL,good ? "Centering map" : "Waiting for GPS",0x60f6d1);
                label(dc,214,G.FONT_XTINY,"START to run",G.COLOR_WHITE);
                return;
            }
            if (SMALL && !saved) {checkBuffer(dc);}
            RunMap.onUpdate(dc);
            if (about) {
                label(dc,340,G.FONT_XTINY,world==null || LOCAL_ONLY ? space() : (world.count()<0 ? "No world cache" : "World "+world.count()),0x60f6d1);
            }
            if (blank && session!=null && session.isRecording() && !about) {
                dc.setColor(0x003a26,0x003a26);
                dc.fillRectangle(0,0,dc.getWidth(),38*dc.getHeight()/390);
                label(dc,24,G.FONT_XTINY,"RUN · EST.",0xffcc43);
            }
            if (ready && !saved && !about && session==null) {
                if (sport.equals("run") && gridReceipt!=null) {
                    // Replace idle distance only. Keep run distance during recording.
                    dc.setColor(0x102433,0x102433);
                    dc.fillRectangle(0,0,dc.getWidth(),82*dc.getHeight()/390);
                    label(dc,24,G.FONT_XTINY,pinned ? "Saved area" : "GPS area",0x96d9ff);
                    var totals=gridBig+(gridBig==1 ? " Tile / " : " Tiles / ")+gridMini+(gridMini==1 ? " Tileinho" : " Tileinhos");
                    if (dc.getTextWidthInPixels(totals,G.FONT_XTINY)>dc.getWidth()*60/100) {
                        totals=gridBig+" / "+gridMini;
                    }
                    label(dc,57,G.FONT_XTINY,totals,0x60f6d1);
                }
                dc.setColor(0x061116,0x061116);
                dc.fillRectangle(0,347*dc.getHeight()/390,dc.getWidth(),dc.getHeight());
                label(dc,361,G.FONT_XTINY,world!=null && world.version!=null && !offline ? "History "+world.page : warning()!=null ? warning() : blank ? (localHistory ? "World offline" : "No history") : offline ? "Offline grid" : (roads ? "Map ready" : (tries>=6 ? "Grid only" : "Loading roads")),0x9caeb6);
            }
            return;
        }
        dc.setColor(G.COLOR_WHITE,0x061116); dc.clear();
        label(dc,78,G.FONT_SMALL,"Tile Run",0x60f6d1);
        label(dc,139,G.FONT_XTINY,"pikos.org/tilerun",G.COLOR_WHITE);
        label(dc,198,G.FONT_MEDIUM,code!=null ? code : phase,0xffdf30);
        label(dc,254,G.FONT_XTINY,code!=null ? "Enter code online" : "Garmin Connect",G.COLOR_WHITE);
        label(dc,289,G.FONT_XTINY,sport.equals("run") ? "START to run" : good && (code!=null || offline || (busy && System.getTimer()-requestedAt>6000)) ? "START offline" : (code!=null ? "Valid 10 min" : "START retries"),0x9caeb6);
    }
}
