using Toybox.Lang;
using Toybox.Application.Storage as Store;
using Toybox.Communications as Net;
using Toybox.Timer;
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
    var offline=false;
    var timer,token,code,phase="Connecting",busy=false,ready=false;
    var requested=false,queue=[],batch=0,rx,ry,page=0,tries=0,roads=false;
    function initialize() {
        RunMap.initialize();
        token=Store.getValue("token");
        code=Store.getValue("code");
        var q=Store.getValue("queue") as Lang.Array or Null;
        if (q!=null) { queue=q; }
        timer=new Timer.Timer();
        timer.start(method(:sync),500,false);
    }
    function send(op,args) {
        busy=true;
        args["op"]=op;
        if (token!=null) { args["token"]=token; }
        Net.makeWebRequest("https://pikos.org/tilerun/api/device",args,{
            :method=>Net.HTTP_REQUEST_METHOD_POST,
            :headers=>{"Content-Type"=>Net.REQUEST_CONTENT_TYPE_JSON},
            :responseType=>Net.HTTP_RESPONSE_CONTENT_TYPE_JSON},method(:response));
    }
    function sync() as Void {
        if (busy || session!=null) { return; }
        timer.stop();
        if (token==null) { send("pair",{}); }
        else if (code!=null) { send("check",{}); }
        else if (queue.size()>0) {
            phase="Sending tiles";
            batch=queue.size()>70 ? 70 : queue.size();
            send("push",{"keys"=>queue.slice(0,batch)});
        } else if (!saved && rx!=null && !requested) {
            requested=true;
            phase="Syncing grid";
            send("pull",{"x"=>rx,"y"=>ry});
        } else if (!saved && ready && !roads && tries<6) {
            send("roads",{"x"=>atlas[0][0],"y"=>atlas[1][0],"page"=>page});
        } else if (!ready && !saved) { phase="Waiting for GPS"; }
        Ui.requestUpdate();
    }
    function response(rc as Lang.Number,d as Lang.Dictionary or Lang.String or Lang.ByteArray or Toybox.PersistedContent.Iterator or Null) as Void {
        busy=false;
        if (rc!=200 || !(d instanceof Lang.Dictionary)) {
            phase=saved ? "Queued" : "Offline · retry";
            offline=true;
            if (!saved && !ready && code==null && queue.size()==0 && Store.getValue("region")!=null) {
                var reg=Store.getValue("region") as Lang.Array or Null;
                var rows=Store.getValue("first") as Lang.Array or Null;
                rows.addAll(Store.getValue("last"));
                install(reg[0],reg[1],rows,reg[2]);
                requested=true;
            }
            Ui.requestUpdate();
            return;
        }
        offline=false;
        var status=d["status"];
        if (d["code"]!=null) {
            token=d["token"]; code=d["code"];
            Store.setValue("token",token); Store.setValue("code",code);
            phase="Link watch";
            timer.start(method(:sync),5000,false);
        } else if (status.equals("pending")) {
            timer.start(method(:sync),5000,false);
        } else if (status.equals("expired")) {
            Store.clearValues();
            token=null; code=null; queue=[]; ready=false; requested=false;
            phase="Link expired";
        } else if (status.equals("linked")) {
            Store.deleteValue("code"); code=null; sync();
        } else if (status.equals("saved")) {
            queue=queue.slice(batch,queue.size());
            Store.setValue("queue",queue);
            phase="Synced"; sync();
        } else if (status.equals("ok")) {
            Store.deleteValue("region");
            Store.setValue("first",d["bits"].slice(0,48));
            Store.setValue("last",d["bits"].slice(48,96));
            Store.setValue("region",[d["x"],d["y"],d["large"]]);
            install(d["x"],d["y"],d["bits"],d["large"]);
            sync();
        } else if (status.equals("building")) {
            if (saved) { sync(); return; }
            tries++;
            timer.start(method(:sync),15000,false);
        } else if (status.equals("roads")) {
            if (saved) { sync(); return; }
            try {
                for (var i=0;i<d["rows"].size();i++) {
                    var row=d["rows"][i];
                    Store.setValue("v"+row[0],[atlas[0][0],atlas[1][0],row[1]]);
                }
                cacheArea=-1;
                if (d["more"]) { page++; timer.start(method(:sync),300,false); }
                else { Store.setValue("roads",[atlas[0][0],atlas[1][0]]); roads=true; }
            } catch (e) { tries=6; }
        }
        Ui.requestUpdate();
    }
    function install(a,b,rows,parents) {
        atlas=[[a],[b],[rows],[parents],48.0,48.0];
        bits=atlas[2]; large=atlas[3]; cacheArea=-1;
        var reg=Store.getValue("roads") as Lang.Array or Null;
        roads=reg!=null && reg[0]==a && reg[1]==b;
        ready=true; outside=true;
    }
    function loadTile(id) {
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
    function updatePosition(ll,now) {
        if (rx==null) {
            rx=origin((ll[1]+180.0d)*131072.0d/360.0d);
            ry=origin((1.0d-Math.ln(Math.tan(0.7853981633974483d+ll[0]*0.008726646259971648d))/3.141592653589793d)*65536.0d);
            if (token!=null && code==null && !ready) { sync(); }
        }
        if (ready) { RunMap.updatePosition(ll,now); }
    }
    function toggle() {
        if (saved) { System.exit(); return; }
        if (!ready || (outside && session==null)) {
            if (!busy) { requested=false; sync(); }
            return;
        }
        RunMap.toggle();
    }
    function finish() {
        if (session==null) { return; }
        RunMap.finish();
        if (saved) {
            queue=fresh.keys();
            Store.setValue("queue",queue);
            if (queue.size()>0) { Store.deleteValue("region"); }
            phase=queue.size()>0 ? "Queued" : "No new tiles";
            if (!busy) { timer.start(method(:sync),300,false); }
        }
    }
    function onUpdate(dc) {
        if (saved || ready || about) {
            RunMap.onUpdate(dc);
            if (ready && !saved && !about && session==null && !outside) {
                dc.setColor(0x061116,0x061116);
                dc.fillRectangle(0,347*dc.getHeight()/390,dc.getWidth(),dc.getHeight());
                label(dc,361,G.FONT_XTINY,offline ? "Offline grid" : (roads ? "Map ready" : (tries>=6 ? "Grid only" : "Loading roads")),0x9caeb6);
            }
            return;
        }
        dc.setColor(G.COLOR_WHITE,0x061116); dc.clear();
        label(dc,78,G.FONT_SMALL,"Tile Run",0x60f6d1);
        label(dc,139,G.FONT_XTINY,"pikos.org/tilerun",G.COLOR_WHITE);
        label(dc,198,G.FONT_MEDIUM,code!=null ? code : phase,0xffdf30);
        label(dc,254,G.FONT_XTINY,code!=null ? "Enter code online" : "Garmin Connect",G.COLOR_WHITE);
        label(dc,289,G.FONT_XTINY,code!=null ? "Valid 10 min" : "START retries",0x9caeb6);
    }
}
