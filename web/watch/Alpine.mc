using Toybox.Activity;
using Toybox.Graphics as G;
using Toybox.System;
using Toybox.Math;
using Toybox.WatchUi as Ui;
using Toybox.Application.Storage as Store;
using Toybox.StringUtil as Codec;
using Toybox.Lang;

class Alpine extends CloudMap {
    var stats=true,up=0,down=0,rate=null,speed=null,peak=null,alt=null,readings=[];
    var shade=null,shadePos=0,shadeIndex=0;
    var colors=[0,0xffe600,0xffa000,0xff6000,0xfa2828,0x941b32,0x1e609c,0x358de8,0x82adde];
    function initialize() { CloudMap.initialize(); level=4; stats=sport.equals("mountain"); }
    function findTargets() {}
    function visit() {}
    function overviewTile(dc,ox,oy,s,pos) {}
    function switchPage() {
        if (sport.equals("mountain")) { stats=!stats; Ui.requestUpdate(); }
    }
    function zoom(dir) {
        if (dir==0) { switchPage(); return; }
        stats=false;
        RunMap.zoom(dir);
        if (level<2) { level=2; }
    }
    function toggle() {
        if (session!=null && session.isRecording()) { totals(Activity.getActivityInfo()); }
        readings=[]; rate=null; speed=null;
        CloudMap.toggle();
    }
    function finish() {
        if (session!=null) {
            if (session.isRecording()) { totals(Activity.getActivityInfo()); }
            RunMap.finish();
        }
    }
    // Decreasing queue of candidate peaks. A newer equal or faster fix
    // outlasts the slower ones. Elapsed time includes time spent paused.
    var peaks=[],firstPeak=0;
    function recentPeak(now,sample) {
        var n=peaks.size();
        if (n>0 && now<peaks[n-1][0]) {peaks=[];firstPeak=0;n=0;}
        while (firstPeak<n && now-peaks[firstPeak][0]>=300000) {firstPeak++;}
        if (sample!=null && sample>=0) {
            while (n>firstPeak && peaks[n-1][1]<=sample) {n--;}
        }
        if (n==firstPeak) {peaks=[];firstPeak=0;}
        else if (firstPeak>=32 || n<peaks.size()) {
            peaks=peaks.slice(firstPeak,n);
            firstPeak=0;
        }
        if (sample!=null && sample>=0) {peaks.add([now,sample]);}
        return peaks.size()==0 ? null : peaks[firstPeak][1];
    }
    function updatePosition(ll,now) {
        CloudMap.updatePosition(ll,now);
        var a=Activity.getActivityInfo();
        alt=a.altitude;
        if (session==null || !session.isRecording()) { return; }
        totals(a);
        speed=sport.equals("ski") ? recentPeak(now,a.currentSpeed) : a.currentSpeed;
        if (alt==null) { readings=[]; rate=null; return; }
        readings.add([now,alt]);
        while (readings.size()>1 && (now-readings[0][0]>30000 || now<readings[0][0])) {
            readings.remove(readings[0]);
        }
        var dt=now-readings[0][0];
        rate=dt>=5000 ? ((alt-readings[0][1])*3600000.0/dt).toNumber() : null;
    }
    // Snapshot before stopping. The activity object may reset on save.
    function totals(a) {
        if (a.totalAscent!=null) { up=a.totalAscent.toNumber(); }
        if (a.totalDescent!=null) { down=a.totalDescent.toNumber(); }
        if (a.elapsedDistance!=null) { savedKm=a.elapsedDistance/1000.0; }
        if (a.maxSpeed!=null && (peak==null || a.maxSpeed>peak)) {peak=a.maxSpeed;}
        if (good && a.currentSpeed!=null && (peak==null || a.currentSpeed>peak)) {peak=a.currentSpeed;}
    }
    // Read the same 64 x 64 raster cell that the position marker covers.
    var lastCell=-1,lastClass=0;
    function shapes(id) {
        var e=Store.getValue("h"+id) as Lang.Array or Null;
        if (e==null || !e[0].equals(layerTag)) {return null;}
        return Codec.convertEncodedString(e[1],{:fromRepresentation=>Codec.REPRESENTATION_STRING_BASE64,:toRepresentation=>Codec.REPRESENTATION_BYTE_ARRAY});
    }
    function terrainClass() {
        var gx=(x*8).toNumber(),gy=(y*8).toNumber();
        var cell=gy*768+gx;
        if (cell==lastCell) {return lastClass;}
        var packed=shapes(gy/32*24+gx/32);
        var value=0;
        if (packed!=null) {
            var u=gx%32,v=gy%32;
            for (var i=0;i<packed.size();i+=3) {
                var rect=packed[i]+packed[i+1]*256+packed[i+2]*65536;
                var dx=u-rect%32,dy=v-(rect/32)%32;
                if (dx>=0 && dy>=0 && dx<=(rect/1024)%32 && dy<=(rect/32768)%32) {
                    value=rect/1048576;break;
                }
            }
        }
        lastCell=cell;lastClass=value;
        return value;
    }
    function install(a,b,rows,parents) {
        lastCell=-1;
        CloudMap.install(a,b,rows,parents);
    }
    function terrainText() {
        if (mapSide==768 && (terrain==0 || terrainReady)) {return "Regional overview";}
        if (terrain==0) {return "No terrain";}
        if (!terrainReady) {return layerTries>=8 ? "No terrain" : "Loading terrain";}
        if (!good || outside) {return terrain==1 ? "NVE / runout" : "DEM slope";}
        var band=terrainClass();
        if (band>=6) {return "NVE runout";}
        if (band==0) {return terrain==1 ? "NVE unshaded" : "DEM <25°";}
        var low=(terrain==1 ? 30 : 25)+(band-1)*5;
        return (terrain==1 ? "NVE " : "DEM ")+low+(band==5 ? "°+" : "-"+(low+5)+"°");
    }
    // Four quadrants of vector rectangles per road tile. Resume mid-list
    // on the next frame to keep dense areas within the watch time budget.
    function hasLayer(){return contourReady || (terrainReady && terrain!=0);}
    // Each polyline starts with its 50 m level and point count. Thin the
    // intermediate lines at small scales. Roads and hazards are drawn later.
    var contourLabel=false;
    function paintContours(dc,tile,span,budget) {
        if (!contourReady || !insideTile(tile[0],12)) {return true;}
        if (shade==null) {
            contourLabel=false;
            var e=Store.getValue("c"+tile[0]) as Lang.Array or Null;
            if (e==null || !contourTag.equals(e[0])) {return true;}
            shade=Codec.convertEncodedString(e[1],{:fromRepresentation=>Codec.REPRESENTATION_STRING_BASE64,:toRepresentation=>Codec.REPRESENTATION_BYTE_ARRAY});
            shadeIndex=0;
        }
        while (shadeIndex<shade.size()) {
            if (budget<=0) {return false;}
            var z=shade[shadeIndex], n=shade[shadeIndex+1];
            shadeIndex+=2;
            var major=z%2==0;
            if ((span<256 && !major) || (span<128 && z%4!=0)) {shadeIndex+=n*2;continue;}
            dc.setColor(major ? 0xf2d3a0 : 0xad895e,G.COLOR_TRANSPARENT);
            dc.setPenWidth(major && span>=256 ? 2 : 1);
            var px=0,py=0;
            for (var j=0;j<n;j++) {
                var u=tile[1]+(shade[shadeIndex]*span+127)/255;
                var v=tile[2]+(shade[shadeIndex+1]*span+127)/255;
                shadeIndex+=2;
                if (j>0) {dc.drawLine(px,py,u,v);}
                if (!contourLabel && major && span>=256 && j==n/2 &&
                    u>tile[1]+36 && u<tile[1]+span-36 && v>tile[2]+24 && v<tile[2]+span-24) {
                    var text=(z*50).toString();
                    var style=G.TEXT_JUSTIFY_CENTER|G.TEXT_JUSTIFY_VCENTER;
                    dc.setColor(0x141a20,G.COLOR_TRANSPARENT);
                    dc.drawText(u+1,v+1,G.FONT_XTINY,text,style);
                    dc.drawText(u-1,v-1,G.FONT_XTINY,text,style);
                    dc.setColor(0xf2d3a0,G.COLOR_TRANSPARENT);
                    dc.drawText(u,v,G.FONT_XTINY,text,style);
                    contourLabel=true;
                }
                px=u;py=v;
            }
            budget-=n+3;
        }
        shade=null;
        return true;
    }
    function paint(dc,tile,span) {
        if (!insideTile(tile[0],12)) {return true;}
        if (shade==null) {shadePos=terrainReady && terrain!=0 && sameTerrain() ? 0 : 4;}
        var budget=150;
        while (shadePos<4) {
            var qx=shadePos%2,qy=shadePos/2;
            if (shade==null) {
                shade=shapes((tile[0]/12*2+qy)*24+tile[0]%12*2+qx);
                shadeIndex=0;
                if (shade==null) {shadePos++;continue;}
            }
            while (shadeIndex<shade.size()) {
                if (budget<=0) {return false;}
                var r=shade[shadeIndex]+shade[shadeIndex+1]*256+shade[shadeIndex+2]*65536;
                shadeIndex+=3; budget--;
                var u=qx*32+r%32,v=qy*32+(r/32)%32;
                var w=(r/1024)%32+1,h=(r/32768)%32+1;
                var l=u*span/64,t=v*span/64;
                dc.setColor(colors[r/1048576],G.COLOR_TRANSPARENT);
                dc.fillRectangle(tile[1]+l,tile[2]+t,((u+w)*span+63)/64-l,((v+h)*span+63)/64-t);
            }
            shadePos++;shade=null;
        }
        return paintContours(dc,tile,span,budget);
    }
    function hazard(dc,px,py) {
        // Draw the sign independently of the watch's font and Unicode support.
        var ink=0x101417, yellow=0xffdf00;
        dc.setColor(ink,G.COLOR_TRANSPARENT);
        dc.fillPolygon([[px,py-20],[px+20,py+15],[px-20,py+15]]);
        dc.setColor(yellow,G.COLOR_TRANSPARENT);
        dc.fillPolygon([[px,py-14],[px+15,py+12],[px-15,py+12]]);
        dc.setColor(ink,G.COLOR_TRANSPARENT);
        dc.fillRectangle(px-2,py-5,5,9);
        dc.fillCircle(px,py+8,2);
    }
    function map(dc) {
        var span=levels[level], s=span/8;
        var mx=good ? x : 48.0,my=good ? y : 48.0;
        var ox=dc.getWidth()/2-(mx*s).toNumber(),oy=dc.getHeight()/2-(my*s).toNumber();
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
                hazard(dc,px,py);
            }
        }
        if (good) { marker(dc,dc.getWidth()/2,dc.getHeight()/2); }
    }
    var peakSymbol=null;
    function drawPeak(dc,text) {
        if (peakSymbol==null) { peakSymbol=Ui.loadResource(Rez.Drawables.PeakSpeed); }
        var gap=dc.getWidth()*7/390;
        var w=peakSymbol.getWidth()+gap;
        var left=(dc.getWidth()-w-dc.getTextWidthInPixels(text,G.FONT_XTINY))/2;
        var cy=dc.getHeight()*337/390;
        // Align the math axis of the equals sign with the centre of the digits.
        dc.drawBitmap(left,cy-peakSymbol.getHeight()/4,peakSymbol);
        dc.setColor(G.COLOR_WHITE,G.COLOR_TRANSPARENT);
        dc.drawText(left+w,cy,G.FONT_XTINY,text,G.TEXT_JUSTIFY_LEFT|G.TEXT_JUSTIFY_VCENTER);
    }
    function onUpdate(dc) {
        if (!ready && !saved) { CloudMap.onUpdate(dc); return; }
        dc.setColor(G.COLOR_WHITE,0x061116);dc.clear();
        var active=session!=null && session.isRecording();
        var title=saved ? "SAVED" : (session==null ? "READY" : (active ? "RECORDING" : "PAUSED"));
        if (!good && session==null && !saved) {title="MAP PREVIEW";}
        if (about) {
            label(dc,70,G.FONT_SMALL,"Terrain",0x6fffd0);
            label(dc,119,G.FONT_XTINY,"NVE / Mapzen DEM",G.COLOR_WHITE);
            label(dc,160,G.FONT_XTINY,"© OpenStreetMap",G.COLOR_WHITE);
            label(dc,202,G.FONT_XTINY,"! Reported hazard",0xffdf00);
            label(dc,242,G.FONT_XTINY,"Check details online",0xffdf00);
            label(dc,284,G.FONT_XTINY,"No safety rating",0xffbc43);
            label(dc,326,G.FONT_XTINY,space(),G.COLOR_WHITE);
            return;
        }
        var rateText=good && active && rate!=null ? (rate>0 ? "+" : "")+rate+" m/h" : null;
        label(dc,active && !stats ? 29 : 42,G.FONT_XTINY,title,active || saved ? 0x53ffb2 : 0xffc338);
        var layer=terrainText();
        var stopped=saved || (session!=null && !active);
        if (stopped) {
            label(dc,91,G.FONT_MEDIUM,savedKm.format("%.2f")+" km",G.COLOR_WHITE);
            label(dc,150,G.FONT_SMALL,"Climb +"+up+" m",0x71efcd);
            label(dc,201,G.FONT_SMALL,"Descent "+down+" m",0x9fd1ef);
            label(dc,254,G.FONT_XTINY,"PEAK SPEED",0xffc338);
            label(dc,296,G.FONT_SMALL,(peak==null ? "--" : (peak*3.6).format("%.1f"))+" km/h",G.COLOR_WHITE);
        } else if (stats) {
            label(dc,88,G.FONT_MEDIUM,savedKm.format("%.2f")+" km",G.COLOR_WHITE);
            label(dc,138,G.FONT_SMALL,"+"+up+" m   -"+down+" m",0x71efcd);
            label(dc,185,G.FONT_SMALL,(active && good && speed!=null ? (speed*3.6).format("%.1f") : "--")+" km/h",0xffc338);
            label(dc,230,G.FONT_XTINY,rateText!=null ? rateText : (alt==null ? "-- m" : alt.toNumber()+" m"),G.COLOR_WHITE);
            label(dc,268,G.FONT_XTINY,layer,0x9fd1ef);
        } else {
            var top=active ? 82 : 65;
            if (active) {
                var color=rateText==null || rate==0 ? G.COLOR_WHITE : (rate>0 ? 0x71efcd : 0x9fd1ef);
                label(dc,61,G.FONT_XTINY,rateText==null ? "-- m/h" : rateText,color);
            }
            dc.setClip(0,dc.getHeight()*top/390,dc.getWidth(),dc.getHeight()*(285-top)/390);
            if (!good || !outside) { map(dc); } else { label(dc,179,G.FONT_SMALL,"Outside map",G.COLOR_WHITE); }
            dc.clearClip();
            label(dc,302,G.FONT_XTINY,layer,0xffc338);
            if (active) {
                var ski=sport.equals("ski");
                var value=good && speed!=null ? (speed*3.6).format("%.1f") : "--";
                if (ski) {drawPeak(dc,value+" km/h");}
                else {label(dc,344,G.FONT_XTINY,value+" km/h",G.COLOR_WHITE);}
                return;
            }
        }
        if (!good && !saved && session==null) {label(dc,344,G.FONT_XTINY,"Finding GPS",0x9fd1ef);return;}
        if (!saved && warning()!=null && session==null) {label(dc,344,G.FONT_XTINY,warning(),0xffbc43);return;}
        if (stats && !stopped) { label(dc,305,G.FONT_XTINY,warning()!=null ? warning() : offline ? "Offline" : roads ? "OSM ready" : (tries>=6 ? "No roads" : "Loading roads"),0x9caeb6); }
        if (session==null && !saved && ready && wantsContours() && !offline) {label(dc,344,G.FONT_XTINY,"Loading contours",0x9fd1ef);return;}
        var tip=saved ? "BACK exits" : (active ? "BACK page" : (session!=null ? "BACK saves" : (good ? (outside ? "Outside map" : "START") : "GPS")));
        if (saveFailed || startFailed) { tip="Retry"; }
        label(dc,344,G.FONT_XTINY,tip,G.COLOR_WHITE);
    }
}
