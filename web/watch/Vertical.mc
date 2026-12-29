using Toybox.Application;
using Toybox.Activity;
using Toybox.WatchUi as Ui;
class PikosField extends Application.AppBase {
 function initialize(){AppBase.initialize();}
 function getInitialView(){return [new Vertical()];}
}
class Vertical extends Ui.SimpleDataField {
 var samples=[];
 function initialize(){SimpleDataField.initialize();label="Vertical m/h";}
 function compute(info as Activity.Info) {
    var now=info.timerTime,a=info.altitude;
    if (a==null || now==null || info.timerState!=Activity.TIMER_STATE_ON) {samples=[];return "--";}
    if (samples.size()>0 && samples[0][0]>now) {samples=[];}
    samples.add([now,a]);
    while (samples.size()>31 || now-samples[0][0]>30000) {samples.remove(samples[0]);}
    var dt=now-samples[0][0];
    if (dt<5000) {return "--";}
    return ((a-samples[0][1])*3600000.0/dt).toNumber();
 }
}
