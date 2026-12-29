using Toybox.Activity;
using Toybox.Graphics as G;
using Toybox.System;
using Toybox.Math;
using Toybox.WatchUi as Ui;
using Toybox.Application.Storage as Store;
using Toybox.StringUtil as Codec;
using Toybox.Lang;

class Alpine extends CloudMap {
    var stats=true,up=0,down=0,rate=null,speed=null,alt=null,readings=[];
    var shade=null,shadePos=0,shadeIndex=0;
    var colors=[0,0xffe600,0xffa000,0xff6000,0xfa2828,0x941b32,0x1e609c,0x358de8,0x82adde];
    function initialize() { CloudMap.initialize(); level=4; }
    function findTargets() {}
    function visit() {}
    function overviewTile(dc,ox,oy,s,pos) {}
    function switchPage() { stats=!stats; Ui.requestUpdate(); }
    function zoom(dir) {
        if (dir==0) { switchPage(); return; }
        stats=false;
        RunMap.zoom(dir);
        if (level<2) { level=2; }
    }
    function toggle() {
        readings=[]; rate=null; speed=null;
        CloudMap.toggle();
    }
    function finish() {
        if (session!=null) { RunMap.finish(); }
    }
    function updatePosition(ll,now) {
        CloudMap.updatePosition(ll,now);
        var a=Activity.getActivityInfo();
        alt=a.altitude;
        if (session==null || !session.isRecording()) { return; }
        if (a.totalAscent!=null) { up=a.totalAscent.toNumber(); }
        if (a.totalDescent!=null) { down=a.totalDescent.toNumber(); }
        if (a.elapsedDistance!=null) { savedKm=a.elapsedDistance/1000.0; }
        if (alt==null) { readings=[]; rate=null; return; }
        readings.add([now,alt]);
        while (readings.size()>1 && (now-readings[0][0]>30000 || now<readings[0][0])) {
            readings.remove(readings[0]);
        }
        var dt=now-readings[0][0];
        rate=dt>=5000 ? ((alt-readings[0][1])*3600000.0/dt).toNumber() : null;
        speed=a.currentSpeed;
    }
    // Render the encoded terrain a few rows at a time inside the map cache.
    function hasLayer(){return terrainReady && terrain!=0;}
    function paint(dc,tile,span) {
        if (!terrainReady || terrain==0 || !sameTerrain()) { return true; }
        if (shade==null) {
            var e=Store.getValue("h"+tile[0]) as Lang.Array or Null;
            if (e==null || !e[0].equals(layerTag)) { return true; }
            shade=Codec.convertEncodedString(e[1],{:fromRepresentation=>Codec.REPRESENTATION_STRING_BASE64,:toRepresentation=>Codec.REPRESENTATION_BYTE_ARRAY});
            shadePos=0;shadeIndex=0;
        }
        var budget=320;
        while (shadeIndex<shade.size() && budget>0) {
            var b=shade[shadeIndex]; shadeIndex++;budget--;
            var n=b%16+1,c=b/16;
            if (c>0) {
                var l=tile[1]+(shadePos%64)*span/64,t=tile[2]+(shadePos/64)*span/64;
                dc.setColor(colors[c],G.COLOR_TRANSPARENT);
                dc.fillRectangle(l,t,n*span/64,span/64);
            }
            shadePos+=n;
        }
        if (shadeIndex<shade.size()) { return false; }
        shade=null; return true;
    }
    function map(dc) {
        var span=levels[level], s=span/8;
        var ox=dc.getWidth()/2-(x*s).toNumber(),oy=dc.getHeight()/2-(y*s).toNumber();
        vectors(dc,ox,oy,span);
        var k,a,b;
        if (path!=null) {
            for (var pass=0;pass<2;pass++) {
                dc.setPenWidth(pass==0 ? 6 : 3);
                dc.setColor(pass==0 ? 0x08151f : 0x36ffda,G.COLOR_TRANSPARENT);
                for (k=1;k<path.size();k++) {
                    a=path[k-1]; b=path[k];
                    dc.drawLine(ox+a[0]*s/256,oy+a[1]*s/256,ox+b[0]*s/256,oy+b[1]*s/256);
                }
            }
        }
        dc.setPenWidth(1);
        if (spots!=null) {
            for (k=0;k<spots.size();k++) {
                a=spots[k]; var px=ox+a[0]*s/256,py=oy+a[1]*s/256;
                if (px<0 || py<0 || px>dc.getWidth() || py>dc.getHeight()) { continue; }
                dc.setColor(0x250622,G.COLOR_TRANSPARENT);dc.fillCircle(px,py,14);
                dc.setColor(0xff72d1,G.COLOR_TRANSPARENT);
                dc.drawText(px,py,G.FONT_XTINY,a[3] ? "?" : ["!","C","V","R","!"][a[2]],G.TEXT_JUSTIFY_CENTER|G.TEXT_JUSTIFY_VCENTER);
            }
        }
        if (good) { marker(dc,dc.getWidth()/2,dc.getHeight()/2); }
    }
    function onUpdate(dc) {
        if (!ready && !saved) { CloudMap.onUpdate(dc); return; }
        dc.setColor(G.COLOR_WHITE,0x061116);dc.clear();
        var active=session!=null && session.isRecording();
        var title=saved ? "SAVED" : (session==null ? "READY" : (active ? "RECORDING" : "PAUSED"));
        if (about) {
            label(dc,70,G.FONT_SMALL,"Terrain",0x6fffd0);
            label(dc,119,G.FONT_XTINY,"NVE / Mapzen DEM",G.COLOR_WHITE);
            label(dc,160,G.FONT_XTINY,"© OpenStreetMap",G.COLOR_WHITE);
            label(dc,202,G.FONT_XTINY,"C cornice  V crevasse",0xff72d1);
            label(dc,242,G.FONT_XTINY,"R rockfall  ? disputed",0xff72d1);
            label(dc,284,G.FONT_XTINY,"No safety rating",0xffbc43);
            label(dc,326,G.FONT_XTINY,space(),G.COLOR_WHITE);
            return;
        }
        label(dc,42,G.FONT_XTINY,title,active || saved ? 0x53ffb2 : 0xffc338);
        var layer=terrain==0 ? "No terrain" : (!terrainReady ? (layerTries>=8 ? "No terrain" : "Loading terrain") : (terrain==1 ? "NVE / runout" : "DEM slope"));
        if (offline) { layer="Cached "+layer; }
        if (stats || saved) {
            label(dc,88,G.FONT_MEDIUM,savedKm.format("%.2f")+" km",G.COLOR_WHITE);
            label(dc,139,G.FONT_SMALL,"+"+up+" m   -"+down+" m",0x71efcd);
            label(dc,187,G.FONT_SMALL,good && rate!=null && active ? (rate>0 ? "+" : "")+rate+" m/h" : (alt==null ? "-- m" : alt.toNumber()+" m"),G.COLOR_WHITE);
            var valid=active && good && rate!=null && rate<0 && speed!=null;
            label(dc,232,G.FONT_XTINY,valid ? (speed/1000.0).format("%.4f")+" km/s" : "Descent -- km/s",0xffc338);
            label(dc,268,G.FONT_XTINY,valid ? (speed*3.6).format("%.1f")+" km/h" : layer,0x9fd1ef);
        } else {
            dc.setClip(0,dc.getHeight()*65/390,dc.getWidth(),dc.getHeight()*220/390);
            if (!outside) { map(dc); } else { label(dc,179,G.FONT_SMALL,"Outside map",G.COLOR_WHITE); }
            dc.clearClip();
            label(dc,302,G.FONT_XTINY,layer,0xffc338);
        }
        if (!saved && warning()!=null && session==null) {label(dc,344,G.FONT_XTINY,warning(),0xffbc43);return;}
        if (stats && !saved) { label(dc,305,G.FONT_XTINY,roads ? "OSM ready" : (tries>=6 ? "No roads" : "Loading roads"),0x9caeb6); }
        var tip=saved ? "BACK exits" : (active ? "BACK page" : (session!=null ? "BACK saves" : (good ? (outside ? "Outside map" : "START") : "GPS")));
        if (saveFailed || startFailed) { tip="Retry"; }
        label(dc,344,G.FONT_XTINY,tip,G.COLOR_WHITE);
    }
}
