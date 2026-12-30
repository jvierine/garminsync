// Inserted only in simulator builds. All input goes through production delegates.
    var clock,step=0,buttons;
    function onStart(state) {}
    function begin() {
        screen.code="DEMO1234";
        screen.token=null;
        clock=new Timer.Timer();
        clock.start(method(:advance),950,true);
    }
    function check(ok,name) {
        System.println((ok ? "PASS " : "FAIL ")+name);
    }
    function press() {
        if (TOUCH) {buttons.onTap(new TestEvent(0));}
        else {buttons.onKey(new TestEvent(Ui.KEY_ENTER));}
    }
    function prepareMap() {
        screen.code=null;
        screen.planning=true;
        screen.pinned=true;
        if (screen.LOCAL_ONLY) {screen.mapSide=32;}
        var grid=screen.world.unpack(screen.world.decode("PACKED"));
        screen.install(72392,29624,grid[0],grid[1]);
        for (var j=4;j<9;j++) {
            for (var i=4;i<10;i++) {
                Store.setValue("v"+(j*12+i),[72392,29624,"ROAD"]);
            }
        }
        screen.roads=true;
        screen.gridReceipt="fixture"; screen.gridBig=1; screen.gridMini=1;
        check(screen.fresh.size()==0,"preview is not a visit");
        screen.good=true;
        screen.updatePosition(P0,1000);
        if (!TOUCH) {
            buttons.onTap(new TestEvent(0));
            buttons.onSwipe(new TestEvent(Ui.SWIPE_UP));
            check((EARLY_START ? screen.session.isRecording() : screen.session==null) && screen.autoFit,"ignore touch");
        }
        check(!screen.outside && screen.target!=null && screen.mini!=null,"GPS and targets");
    }
    function advance() as Void {
        var name="";
        switch(step) {
        case 0:
            name="pair";
            break;
        case 1:
            if (EARLY_START) {
                press();
                check(screen.session!=null && screen.session.isRecording(),"start before GPS or map");
                check(screen.fresh.size()==0,"no visit before fix");
                press();
                check(!screen.session.isRecording(),"pause before GPS");
                press();
                check(screen.session.isRecording(),"resume before GPS");
            } else {prepareMap();}
            name="ready";
            break;
        case 2:
            if (EARLY_START) {prepareMap();} else {press();}
            check(screen.session!=null && screen.session.isRecording(),"start");
            check(screen.big==0 && screen.small==0,"visited history");
            screen.updatePosition(P1,5000);
            check(screen.big==0 && screen.small==0,"5 m inset");
            screen.updatePosition(P2,9000);
            check(screen.big==1 && screen.small==1 && screen.heading!=null,"large view counts and heading");
            distance.elapsedDistance=106.0;
            name="large";
            break;
        case 3:
            if (TOUCH) {buttons.onTap(new TestEvent(400));}
            else {buttons.onKey(new TestEvent(Ui.KEY_ESC));}
            check(screen.focusMini && screen.autoFit,"change target");
            screen.updatePosition(P3,13000);
            screen.updatePosition(P3,17000);
            check(screen.big==2 && screen.small==2,"mini view counts and deduplication");
            distance.elapsedDistance=960.0;
            name="mini";
            break;
        case 4:
            var before=screen.level;
            if (TOUCH) {buttons.onSwipe(new TestEvent(Ui.SWIPE_DOWN));}
            else {buttons.onKey(new TestEvent(Ui.KEY_DOWN));}
            check(!screen.autoFit && screen.level==before-1,"zoom");
            press();
            screen.updatePosition(P4,21000);
            check(!screen.session.isRecording() && screen.small==2,"pause");
            name="paused";
            break;
        case 5:
            press();
            check(screen.session.isRecording() && screen.small==3,"resume");
            press();
            if (TOUCH) {buttons.onHold(new TestEvent(400));}
            else {buttons.onKey(new TestEvent(Ui.KEY_ESC));}
            check(screen.saved && screen.savedKm>0.95 && screen.big==2 && screen.small==3,"save totals");
            check(screen.queue.size()==7 && screen.runs[0][0]>0 && screen.runs[0][1]==7 && Store.getValue("pendingCount")==1,"offline queue");
            name="saved";
            break;
        case 6:
            screen.token="fixture";
            screen.batch=7;
            var packet=screen.packet(screen.runs[0]);
            check(packet["track"].size()>=4 && packet["metres"]>950,"ordered activity trace");
            screen.handle(200,{"status"=>"saved"});
            check(Store.getValue("trace"+screen.started)==null,"trace cleanup");
            check(screen.queue.size()==0 && screen.runs.size()==0 && Store.getValue("pendingCount")==0,"upload acknowledgement");
            name="synced";
            break;
        default:
            clock.stop();
            System.println("COMPLETE");
            System.exit();
            return;
        }
        Ui.requestUpdate();
        System.println("SHOT "+name+" "+System.getSystemStats().freeMemory);
        step++;
    }
