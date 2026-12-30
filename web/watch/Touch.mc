using Toybox.WatchUi as Ui;
using Toybox.System;
class CloudKeys extends Keys {
    function initialize(v) { Keys.initialize(v); }
    function onTap(evt) {
        if (view.saved) { System.exit(); return true; }
        if (view.about) { return onBack(); }
        if (evt.getCoordinates()[1]<SCREEN_MID || (!view.ready && view.session==null)) { return onSelect(); }
        if (view.session==null) { return onMenu(); }
        if (view.session.isRecording()) { return onBack(); }
        return true;
    }
    function onHold(evt) {
        if (view.session!=null && !view.session.isRecording()) { return onBack(); }
        return true;
    }
    function onSwipe(evt) {
        if (evt.getDirection()==Ui.SWIPE_UP) { return onPreviousPage(); }
        if (evt.getDirection()==Ui.SWIPE_DOWN) { return onNextPage(); }
        return true;
    }
}
