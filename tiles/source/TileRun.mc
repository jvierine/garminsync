using Toybox.Application;
using Toybox.Activity;
using Toybox.ActivityRecording;
using Toybox.Attention;
using Toybox.Graphics as G;
using Toybox.Math;
using Toybox.Lang;
using Toybox.StringUtil as Codec;
using Toybox.Position;
using Toybox.System;
using Toybox.WatchUi as Ui;

class TileRun extends Application.AppBase {
    var screen;
    function initialize() { AppBase.initialize(); }
    function getInitialView() {
        screen = new RunMap();
        return [screen, new Keys(screen)];
    }
    function onStart(state) {
        Position.enableLocationEvents(Position.LOCATION_CONTINUOUS, method(:fix));
    }
    function fix(info as Position.Info) as Void {
        if (screen != null) { screen.fix(info); }
    }
    function onStop(state) {
        Position.enableLocationEvents(Position.LOCATION_DISABLE, null);
        if (screen != null) { screen.finish(); }
    }
}

class Keys extends Ui.InputDelegate {
    var view;
    function initialize(v) { InputDelegate.initialize(); view=v; }
    function onMenu() { view.about=!view.about; Ui.requestUpdate(); return true; }
    function onSelect() { view.toggle(); return true; }
    function onBack() {
        if (view.about) { view.about=false; Ui.requestUpdate(); return true; }
        if (view.session == null) { return false; }
        if (view.session.isRecording()) {
            view.focusMini=!view.focusMini;
            view.zoom(0);
        }
        else { view.finish(); Ui.requestUpdate(); }
        return true;
    }
    function onNextPage() { view.zoom(-1); return true; }
    function onPreviousPage() { view.zoom(1); return true; }
    // BehaviorDelegate can translate swipes into page/back actions before
    // raw gesture handlers run. Only dispatch the FR165 physical keys.
    function onKey(evt) {
        if (view.saved) {
            if (evt.getKey()==Ui.KEY_ESC || evt.getKey()==Ui.KEY_ENTER) { System.exit(); }
            return true;
        }
        switch (evt.getKey()) {
            case Ui.KEY_ENTER: return onSelect();
            case Ui.KEY_ESC: return onBack();
            case Ui.KEY_UP: return onPreviousPage();
            case Ui.KEY_DOWN: return onNextPage();
            case Ui.KEY_MENU: return onMenu();
        }
        return false;
    }
    function onTap(evt) { return true; }
    function onSwipe(evt) { return true; }
    function onHold(evt) { return true; }
    function onRelease(evt) { return true; }
    function onDrag(evt) { return true; }
    function onFlick(evt) { return true; }
}

class RunMap extends Ui.View {
    var saved=false, saveFailed=false;
    var about=false, session=null, startFailed=false;
    var levels=[16,32,64,128,256,384], level=3, autoFit=true, focusMini=false;
    var target, mini, meters=0, heading, history=[], head=0;
    var x=48.0, y=48.0, area=0, good=false, outside=false;
    var atlas, bits, large, fresh, big=0, small=0, savedKm=0.0;
    var images={};
    function initialize() {
        View.initialize();
        atlas=makeAtlas();
        bits=atlas[2];
        large=atlas[3];
        fresh={};
        x=atlas[4]; y=atlas[5]; findTargets();
    }
    function zoom(dir) {
        if (dir==0) { autoFit=true; }
        else {
            autoFit=false;
            level+=dir;
            if (level>5) { level=5; }
            if (level<0) { level=0; }
        }
        Ui.requestUpdate();
    }
    function mapReady() {return true;}
    function toggle() {
        saveFailed=false;
        if (session==null) {
            session=ActivityRecording.createSession({:name=>"Tile Run",:sport=>Activity.SPORT_RUNNING});
        }
        if (session.isRecording()) { session.stop(); }
        else {
            startFailed=!session.start();
            if (!startFailed && good && mapReady() && !outside) { visit(); findTargets(); }
        }
        Ui.requestUpdate();
    }
    function finish() {
        if (session!=null) {
            if (session.isRecording()) { session.stop(); }
            var m=Activity.getActivityInfo().elapsedDistance;
            if (m!=null) { savedKm=m/1000.0; }
            saveFailed=!session.save();
            if (saveFailed) { return; }
            session=null;
            saved=true;
            Position.enableLocationEvents(Position.LOCATION_DISABLE, null);
        }
    }
    function fix(info as Position.Info) as Void {
        good=info.position!=null && info.accuracy>=Position.QUALITY_USABLE;
        if (good) {
            var ll=info.position.toDegrees();
            updatePosition(ll,System.getTimer());
        } else { heading=null; history=[]; head=0; }
        Ui.requestUpdate();
    }
    function updatePosition(ll,now) {
            var gx=(ll[1]+180.0d)*131072.0d/360.0d;
            var gy=(1.0d-Math.ln(Math.tan(0.7853981633974483d+ll[0]*0.008726646259971648d))/3.141592653589793d)*65536.0d;
            meters=305.748* Math.cos(ll[0]*0.017453292519943295d).toFloat();
            movement(gx,gy,now);
            var best=10000.0;
            outside=true;
            for (var a=0; a<atlas[0].size(); a++) {
                var u=(gx-atlas[0][a]).toFloat();
                var v=(gy-atlas[1][a]).toFloat();
                var dist=(u-48)*(u-48)+(v-48)*(v-48);
                if (u>=0 && v>=0 && u<96 && v<96 && dist<best) {
                    area=a; x=u; y=v; best=dist; outside=false;
                }
            }
            if (!outside && session!=null && session.isRecording()) { visit(); }
            if (!outside) { findTargets(); }
    }
    function key(i,j) { return (atlas[0][area]+i).toString()+"/"+(atlas[1][area]+j).toString(); }
    // Work in zoom-17 tile units. The local scale changes with latitude.
    const MARGIN_METERS = 5.0;
    function gap(pos, start, side, inset) {
        if (pos < start+inset) { return start+inset-pos; }
        if (pos > start+side-inset) { return pos-(start+side-inset); }
        return 0;
    }
    function visit() {
        if (meters<=0) { return; }
        var i=x.toNumber(), j=y.toNumber(), inset=MARGIN_METERS/meters;
        var a=i/8, b=j/8;
        // A fix near an internal mini boundary can still confirm its parent.
        var group="p"+key(a*8,b*8);
        var newBig=large[area][b].substring(a,a+1).equals("0") &&
            !fresh.hasKey(group) && gap(x,a*8,8,inset)==0 && gap(y,b*8,8,inset)==0;
        var k=key(i,j);
        var newMini=!fresh.hasKey(k) && bits[area][j].substring(i,i+1).equals("0") &&
            gap(x,i,1,inset)==0 && gap(y,j,1,inset)==0;
        if (newBig) {
            fresh[group]=true; big++;
        }
        if (newMini) {
            fresh[k]=true; small++;
            if (cacheArea==area && cacheScale<=64 && canvas!=null) {
                overviewDot(canvas.getDc(),cacheX+PAN_PAD,cacheY-bufferTop,cacheScale/8,i,j,true);
            }
        }
        if (newBig || newMini) { alertTile(newBig); }
    }
    function alertTile(newBig) {
        var pulses=[new Attention.VibeProfile(100,160)];
        if (newBig) {
            pulses.add(new Attention.VibeProfile(0,120));
            pulses.add(new Attention.VibeProfile(100,260));
        }
        Attention.vibrate(pulses);
        if (Attention has :playTone) {
            Attention.playTone(newBig ? Attention.TONE_SUCCESS : Attention.TONE_MSG);
        }
    }
    function label(dc,cy,font,text,color) {
        dc.setColor(color,G.COLOR_TRANSPARENT);
        // Layout coordinates use the 390 px reference dial. Fit long values
        // to the chord available at this height on a circular display.
        var w=dc.getWidth(), h=dc.getHeight(), y=cy*h/390;
        var edge=y<h-y ? y : h-y;
        var inset=edge-h*10/390;
        if (inset<1) {inset=1;}
        var limit=2*Math.sqrt(inset*(h-inset))-8;
        if (font!=G.FONT_XTINY && dc.getTextWidthInPixels(text,font)>limit) {
            font=G.FONT_SMALL;
            if (dc.getTextWidthInPixels(text,font)>limit) {font=G.FONT_XTINY;}
        }
        dc.drawText(w/2,y,font,text,G.TEXT_JUSTIFY_CENTER|G.TEXT_JUSTIFY_VCENTER);
    }
    // Net displacement divided by elapsed time gives the mean velocity.
    // One sample per second, with a short warm-up and a drift threshold.
    function movement(gx,gy,now) {
        var n=history.size();
        if (n>0) {
            var age=now-history[(head+n-1)%n][0];
            if (age>5000 || age<0) { history=[]; head=0; n=0; }
            else if (age<950) { return; }
        }
        if (n<31) { history.add([now,gx,gy]); n++; }
        else { history[head]=[now,gx,gy]; head=(head+1)%31; }
        heading=null;
        for (var k=0;k<n;k++) {
            var p=history[(head+k)%n];
            if (now-p[0]>30000) { continue; }
            var dx=(gx-p[1]).toFloat(), dy=(gy-p[2]).toFloat();
            var len=Math.sqrt(dx*dx+dy*dy);
            if (now-p[0]>=3000 && len*meters>=8) { heading=[dx/len,dy/len]; }
            break;
        }
    }
    // Search outward until no unseen cell can be closer than the best edge.
    function nearest(step,rows) {
        var u=x/step, v=y/step, a=u.toNumber(), b=v.toNumber();
        var inset=meters>0 ? MARGIN_METERS/meters : 0.0;
        var best=20000.0, answer=null, n=rows.size();
        for (var r=0;r<n && (r==0 || (r-1)*(r-1)<=best);r++) {
            for (var j=b-r;j<=b+r;j++) {
                if (j<0 || j>=n) { continue; }
                var inc=(j==b-r || j==b+r) ? 1 : 2*r;
                for (var i=a-r;i<=a+r;i+=inc) {
                    if (i<0 || i>=n || rows[j].substring(i,i+1).equals("1")) { continue; }
                    if (fresh.hasKey(step==1 ? key(i,j) : "p"+key(i*8,j*8))) { continue; }
                    var dx=gap(x,i*step,step,inset)/step;
                    var dy=gap(y,j*step,step,inset)/step;
                    var d=dx*dx+dy*dy;
                    if (d<best) {
                        best=d;
                        answer=[(i+0.5)*step,(j+0.5)*step,Math.sqrt(d)*step];
                    }
                }
            }
        }
        return answer;
    }
    function findTargets() {
        target=nearest(8,large[area]);
        mini=nearest(1,bits[area]);
    }
    function marker(dc,cx,cy) {
        dc.setColor(0x021219,G.COLOR_TRANSPARENT); dc.fillCircle(cx,cy,10);
        dc.setColor(G.COLOR_WHITE,G.COLOR_TRANSPARENT); dc.fillCircle(cx,cy,9);
        if (heading!=null) {
            var u=heading[0], v=heading[1];
            dc.fillPolygon([[cx+36*u,cy+36*v],[cx-8*v,cy+8*u],[cx+8*v,cy-8*u]]);
        }
        dc.setColor(0x008aff,G.COLOR_TRANSPARENT); dc.fillCircle(cx,cy,6);
    }
    var palette=[0x17252c,0x124470,0x1c3c35,0x3c95be,0x707887,0xa3b5c2,0xf6ebc9,0x57d4c3,0x6bc6ae];
    function loadTile(id) {
        var item=Application.loadResource(tileId(id));
        if (!(item instanceof Lang.Array)) { return item; }
        var data=new [0]b;
        for (var j=0;j<item.size();j++) {
            data.addAll(Codec.convertEncodedString(item[j], {
            :fromRepresentation=>Codec.REPRESENTATION_STRING_BASE64,
            :toRepresentation=>Codec.REPRESENTATION_BYTE_ARRAY
            }));
        }
        return data;
    }
    // One transient viewport in graphics memory. Resume at feature boundaries
    // to stay under the watch watchdog even on the busiest urban streets.
    var bufferTop=0,bufferWidth=0,bufferHeight=0;
    const PAN_PAD=32;
    var canvas, cacheX, cacheY, cacheArea=-1, cacheScale=0;
    var pending=[], remaining=0, data, cursor, limit, group;
    // Paint overview dots once per cached tile. Keep paths visible at low zoom.
    function overviewDot(dc,ox,oy,s,i,j,hit) {
        var cx=ox+i*s+s/2, cy=oy+j*s+s/2;
        dc.setColor(hit ? 0x31efb1 : 0xffdf30,G.COLOR_TRANSPARENT);
        if (s==8) { dc.fillCircle(cx,cy,1); }
        else { dc.drawPoint(cx,cy); }
    }
    function overviewTile(dc,ox,oy,s,pos) {
        var left=(pos%12)*8, top=(pos/12)*8;
        for (var j=top;j<top+8;j++) {
            var row=bits[area][j];
            for (var i=left;i<left+8;i++) {
                if (row.substring(i,i+1).equals("0")) {
                    overviewDot(dc,ox,oy,s,i,j,fresh.size()>0 && fresh.hasKey(key(i,j)));
                }
            }
        }
    }
    function vectors(dc,ox,oy,span) {
        if (canvas==null) {
            // Leave room for panning in either direction before redrawing.
            bufferTop=dc.getHeight()*82/390-12-PAN_PAD;
            bufferWidth=dc.getWidth()+2*PAN_PAD;
            bufferHeight=dc.getHeight()*319/390-bufferTop+PAN_PAD;
            canvas=G.createBufferedBitmap({:width=>bufferWidth,:height=>bufferHeight}).get();
        }
        var pen=canvas.getDc();
        if (area!=cacheArea || span!=cacheScale || ox-cacheX>PAN_PAD || cacheX-ox>PAN_PAD ||
            oy-cacheY>PAN_PAD || cacheY-oy>PAN_PAD) {
            cacheArea=area; cacheScale=span; cacheX=ox; cacheY=oy;
            pen.setColor(palette[0],palette[0]); pen.clear();
            pending=[]; data=null;
            for (var j=0;j<12;j++) {
                var top=oy-bufferTop+j*span;
                if (top+span<=0 || top>=bufferHeight) { continue; }
                for (var i=0;i<12;i++) {
                    var left=ox+PAN_PAD+i*span;
                    if (left+span>0 && left<bufferWidth) { pending.add([area*144+j*12+i,left,top]); }
                }
            }
            remaining=pending.size();
        }
        var budget=900;
        while (remaining>0 && budget>0) {
            var tile=pending[remaining-1];
            if (data==null) {
                data=loadTile(tile[0]); cursor=0; limit=0; group=0;
                budget-=12;
            }
            if (cursor>=limit) {
                if (group>level || group>=4 || cursor>=data.size()) {
                    if (span<=64) {
                        overviewTile(pen,cacheX+PAN_PAD,cacheY-bufferTop,span/8,tile[0]%144);
                        budget-=220;
                    }
                    data=null; remaining--; continue;
                }
                limit=cursor+2+data[cursor]*256+data[cursor+1];
                cursor+=2; group++; continue;
            }
            var style=data[cursor], count=data[cursor+1]; cursor+=2;
            budget-=count+2;
            pen.setColor(palette[style],G.COLOR_TRANSPARENT);
            var polygon=style<3 ? [] : null;
            var width=style==6 ? 4 : (style==7 ? 3 : 2);
            pen.setPenWidth(span<128 ? 1 : (span==128 ? (width+1)/2 : width));
            var lastX=0,lastY=0;
            for (var p=0;p<count;p++) {
                var u=tile[1]+(data[cursor]*span+127)/255;
                var v=tile[2]+(data[cursor+1]*span+127)/255; cursor+=2;
                if (polygon!=null) { polygon.add([u,v]); }
                else if (p>0) { pen.drawLine(lastX,lastY,u,v); }
                lastX=u; lastY=v;
            }
            if (polygon!=null) { pen.fillPolygon(polygon); }
        }
        dc.drawBitmap(ox-cacheX-PAN_PAD,oy-cacheY+bufferTop,canvas);
        if (remaining>0) { Ui.requestUpdate(); }
    }
    function targetsOnly() { return false; }
    function map(dc) {
        var mx=x, my=y;
        if (autoFit) {
            var goal=focusMini ? mini : target;
            var half=focusMini ? 0.5 : 4;
            level=focusMini ? 5 : 3;
            if (goal!=null) {
                mx=(x+goal[0])/2; my=(y+goal[1])/2;
                var width=(mx>x ? mx-x : x-mx)+half;
                var height=(my>y ? my-y : y-my)+half;
                // Leave room for the position arrow and the round display corners.
                while (level>0 && (width*levels[level]>dc.getWidth()*1040/390 ||
                                    height*levels[level]>(dc.getHeight()/2-mapTop-4)*8)) { level--; }
            }
        }
        var scale=levels[level], s=scale/8;
        var ox=dc.getWidth()/2-(mx*s).toNumber(), oy=dc.getHeight()/2-(my*s).toNumber();
        var i,j,px,py;
        if (targetsOnly()) {
            // No bitmap, road data or surrounding grid. Keep the selected
            // target and GPS in view even across the entire local grid.
            dc.setColor(G.COLOR_BLACK,G.COLOR_BLACK);
            dc.clear();
            if (!good) {return;}
            var next=focusMini ? mini : target;
            if (next!=null) {
                var side=focusMini ? 1 : 8;
                var pixels=s.toFloat();
                if (autoFit) {
                    var dx=next[0]-x, dy=next[1]-y;
                    var reach=Math.sqrt(dx*dx+dy*dy)+side*1.42;
                    var fit=(mapBottom-mapTop-24)/reach;
                    if (fit<pixels) {pixels=fit;}
                }
                var cx=dc.getWidth()/2, cy=dc.getHeight()/2;
                var tx=cx+((next[0]-mx)*pixels).toNumber();
                var ty=cy+((next[1]-my)*pixels).toNumber();
                var size=(side*pixels).toNumber();
                if (size<6) {size=6;}
                dc.setColor(focusMini ? G.COLOR_YELLOW : G.COLOR_RED,G.COLOR_TRANSPARENT);
                dc.setPenWidth(size<12 ? 2 : 3);
                dc.drawRectangle(tx-size/2,ty-size/2,size,size);
                dc.setPenWidth(1);
                marker(dc,cx+((x-mx)*pixels).toNumber(),cy+((y-my)*pixels).toNumber());
            } else { marker(dc,dc.getWidth()/2,dc.getHeight()/2); }
            return;
        }
        if (vectorMap()) { vectors(dc,ox,oy,scale); }
        else { raster(dc,ox,oy,scale); }
        if (s>=16) {
            for (j=0;j<96;j++) {
                py=oy+j*s;
                if (py+s<mapTop || py>mapBottom) { continue; }
                for (i=0;i<96;i++) {
                    px=ox+i*s;
                    if (px+s<0 || px>dc.getWidth()) { continue; }
                    if (bits[area][j].substring(i,i+1).equals("0")) {
                        var hit=fresh.hasKey(key(i,j));
                        dc.setColor(hit ? 0x31efb1 : 0xffb731,G.COLOR_TRANSPARENT);
                        if (s>=32) { dc.drawRectangle(px+1,py+1,s-2,s-2); }
                        dc.fillCircle(px+s/2,py+s/2,hit ? 4 : 2);
                    }
                }
            }
        }
        dc.setPenWidth(2);
        dc.setColor(0xff653e,G.COLOR_TRANSPARENT);
        for (j=0;j<12;j++) {
            for (i=0;i<12;i++) {
                if (large[area][j].substring(i,i+1).equals("0") && !fresh.hasKey("p"+key(i*8,j*8))) {
                    dc.drawRectangle(ox+i*scale+2,oy+j*scale+2,scale-4,scale-4);
                }
            }
        }
        if (target!=null) {
            dc.setPenWidth(4);
            dc.drawRectangle(ox+(target[0]-4)*s+2,oy+(target[1]-4)*s+2,scale-4,scale-4);
        }
        dc.setPenWidth(1);
        if (good) { marker(dc,ox+(x*s).toNumber(),oy+(y*s).toNumber()); }
        // Draw last so the position marker cannot hide a nearby tile at overview zoom.
        if (mini!=null) {
            dc.setPenWidth(s>=16 ? 3 : (s>=8 ? 2 : 1));
            dc.setColor(0xffff00,G.COLOR_TRANSPARENT);
            dc.drawRectangle(ox+(mini[0]-0.5)*s,oy+(mini[1]-0.5)*s,s,s);
            dc.setPenWidth(1);
        }
    }
    function raster(dc,ox,oy,scale) {
        var keep={}, i,j,px,py;
        var side=level<3 ? 3 : 12;
        var span=level<3 ? scale*4 : scale;
        var base=area*459+(level<3 ? level*9 : 27+(level-3)*144);

        for (j=0;j<side;j++) {
            py=oy+j*span;
            if (py+span<=mapTop || py>=mapBottom) { continue; }
            for (i=0;i<side;i++) {
                px=ox+i*span;
                if (px+span<=0 || px>=dc.getWidth()) { continue; }
                var id=base+j*side+i;
                if (!images.hasKey(id)) { images[id]=loadTile(id); }
                dc.drawBitmap(px,py,images[id]);
                keep[id]=images[id];
            }
        }
        images=keep;
    }
    var mapTop=0,mapBottom=0;
    function onUpdate(dc) {
        mapTop=dc.getHeight()*82/390;
        mapBottom=dc.getHeight()*319/390;
        dc.setColor(G.COLOR_WHITE,0x061116); dc.clear();
        if (saved) {
            label(dc,56,G.FONT_SMALL,"Run saved",0x55ff98);
            label(dc,106,G.FONT_LARGE,savedKm.format("%.2f")+" km",G.COLOR_WHITE);
            label(dc,162,G.FONT_XTINY,"New Tiles",0xff734b);
            label(dc,199,G.FONT_LARGE,big.toString(),G.COLOR_WHITE);
            label(dc,251,G.FONT_XTINY,"New Tileinhos",0xffdf30);
            label(dc,288,G.FONT_LARGE,small.toString(),G.COLOR_WHITE);
            label(dc,341,G.FONT_XTINY,"BACK to exit",0x9caeb6);
            return;
        }
        if (about) {
            label(dc,68,G.FONT_SMALL,"Tile Run",G.COLOR_WHITE);
            label(dc,116,G.FONT_XTINY,"Tiles",0xff653e);
            label(dc,150,G.FONT_XTINY,"Tileinhos",0xffca32);
            label(dc,194,G.FONT_XTINY,"BACK swaps target",G.COLOR_WHITE);
            label(dc,236,G.FONT_XTINY,"© OpenStreetMap",0x9caeb6);
            label(dc,267,G.FONT_XTINY,"contributors / ODbL",0x9caeb6);
            label(dc,303,G.FONT_XTINY,credit(),0x9caeb6);
            return;
        }
        dc.setClip(0,mapTop,dc.getWidth(),mapBottom-mapTop);
        if (!mapReady()) {
            label(dc,195,G.FONT_SMALL,good ? "Loading map" : "Finding GPS",G.COLOR_WHITE);
        } else if (!outside) { map(dc); }
        else { label(dc,195,G.FONT_SMALL,"Outside map",G.COLOR_WHITE); }
        dc.clearClip();
        var state=good ? "READY" : "GPS";
        var bg=0x102433, fg=0x96d9ff, ink=G.COLOR_WHITE;
        var status="START to run";
        var showTile=targetsOnly() && !focusMini;
        var goal=showTile ? target : mini;
        var footer=good && !outside && goal!=null ? (showTile ? "Tile " : "Tileinho ")+Math.ceil(goal[2]*meters).toNumber()+" m" : "";
        if (session!=null) {
            var m=Activity.getActivityInfo().elapsedDistance;
            if (m!=null) { savedKm=m/1000.0; }
            if (session.isRecording()) {
                state="RUNNING"; bg=0x003a26; fg=0x55ff98;
                if (!mapReady()) { status=good ? "GPS ready" : ""; }
                else if (!good) { status="Finding GPS"; }
                else if (outside) { status="No map"; }
                else if (goal==null) { status=showTile ? "No new Tiles" : "No new Tileinhos"; }
                else { status=footer; }
                footer="+"+big+" / +"+small;
            } else {
                state=(startFailed || saveFailed) ? "ERROR" : "PAUSED";
                bg=0xffad23; fg=0x151009; ink=fg;
                status=startFailed ? "Start failed" : "START resumes";
                footer="BACK saves";
                if (saveFailed) { status="Save failed"; footer="BACK retries"; }
            }
        }
        dc.setColor(bg,G.COLOR_TRANSPARENT);
        dc.fillRectangle(0,0,dc.getWidth(),mapTop);
        label(dc,22,G.FONT_XTINY,state,fg);
        label(dc,59,G.FONT_LARGE,savedKm.format("%.2f")+" km",ink);
        label(dc,334,G.FONT_XTINY,status,0x60f6d1);
        label(dc,364,G.FONT_XTINY,footer,0x9caeb6);
    }
}
