using Toybox.Application;
using Toybox.System;
using Toybox.WatchUi as Ui;
using Toybox.Graphics as G;
using Toybox.Time;
using Toybox.Time.Gregorian;
class PikosFace extends Application.AppBase {
 function initialize(){AppBase.initialize();}
 function getInitialView(){return [new Dial()];}
}
class Dial extends Ui.WatchFace {
 function initialize(){WatchFace.initialize();}
 function onUpdate(dc){
    var d=Gregorian.info(Time.now(),Time.FORMAT_MEDIUM);
    var t=System.getClockTime();
    var w=dc.getWidth(),cx=w/2;
    var align=G.TEXT_JUSTIFY_CENTER|G.TEXT_JUSTIFY_VCENTER;
    dc.setColor(0x75ebcd,G.COLOR_BLACK);dc.clear();
    dc.drawText(cx,w*26/100,G.FONT_XTINY,d.day_of_week+" "+d.day+" "+d.month,align);
    dc.setColor(G.COLOR_WHITE,G.COLOR_TRANSPARENT);
    dc.drawText(cx,cx,G.FONT_NUMBER_THAI_HOT,t.hour.format("%02d")+":"+t.min.format("%02d"),align);
    dc.setColor(0xffb731,G.COLOR_TRANSPARENT);
    dc.drawText(cx,w*74/100,G.FONT_XTINY,System.getSystemStats().battery.format("%.0f")+"%",align);
 }
}
