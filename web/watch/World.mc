using Toybox.Lang;
using Toybox.Application.Storage as Store;
using Toybox.StringUtil as Codec;

// Two banks keep a complete snapshot readable during interrupted downloads.
// Only decode pages intersecting the requested 12 x 12 large-tile window.
class WorldCache {
    var active, slot, page=0, start=0, version=null, size=0, failed=false;
    function initialize() {
        // [bank, number of visits, page count, storage estimate]
        active=Store.getValue("world") as Lang.Array or Null;
        slot=(active!=null && active[0]==0) ? 1 : 0;
        discard(slot);
    }
    function discard(bank) {
        var n=Store.getValue("wn"+bank);
        if (n!=null) {
            for (var i=0;i<n;i++) {Store.deleteValue("w"+bank+"-"+i);}
            Store.deleteValue("wn"+bank);
        }
    }
    function usedBytes() {return size+(active==null ? 0 : active[3]);}
    function count() {return active==null ? -1 : active[1];}
    function pending(n) {
        if (n==null || failed || n==count() || n==version) {return;}
        discard(slot);
        version=n;page=0;start=0;size=0;
    }
    function request() {return {"version"=>version,"page"=>page,"start"=>start};}
    function cancel() {failed=true;version=null;}
    function accept(d,free) {
        if (d["status"].equals("changed")) {pending(d["version"]);return;}
        if (d["version"]!=version || d["page"]!=page || page>=128) {cancel();return;}
        var raw=d["data"];
        if (raw.length()*3/4+128>free) {cancel();return;}
        if (raw.length()>0) {
            Store.setValue("wn"+slot,page+1);
            Store.setValue("w"+slot+"-"+page,[d["first"],d["last"],decode(raw)]);
            size+=raw.length()*3/4+128;
            page++;
        }
        start=d["next"];
        if (start!=null) {return;}
        var next=[slot,version,page,size];
        Store.setValue("world",next);
        clearDelta();
        active=next;
        slot=1-slot; version=null; size=0;
        discard(slot);
    }
        var nib=["0000","1000","0100","1100","0010","1010","0110","1110",
                 "0001","1001","0101","1101","0011","1011","0111","1111"];
    function decode(raw) {
        return Codec.convertEncodedString(raw,{
            :fromRepresentation=>Codec.REPRESENTATION_STRING_BASE64,
            :toRepresentation=>Codec.REPRESENTATION_BYTE_ARRAY}) as Lang.ByteArray;
    }
    // One bit per visited cell. Only the visible region needs strings
    // in working memory for RunMap's existing fast row lookups.
    function unpack(buf) {
        var result=[[],[]], pos=0;
        for (var layer=0;layer<2;layer++) {
            var side=layer==0 ? 96 : 12;
            for (var row=0;row<side;row++) {
                var s="";
                for (var i=0;i<side;i+=4) {
                    var b=buf[pos/2];
                    s+=nib[pos%2==0 ? b%16 : b/16];
                    pos++;
                }
                result[layer].add(s);
            }
        }
        return result;
    }
    // Preserve earned visits between a successful upload and the next
    // complete snapshot, even when the next activity starts offline.
    function remember(keys) {
        var n=Store.getValue("deltaN");
        if (n==null) {n=0;}
        Store.setValue("delta"+n,keys);
        Store.setValue("deltaN",n+1);
    }
    function clearDelta() {
        var n=Store.getValue("deltaN");
        if (n==null) {return;}
        for (var i=0;i<n;i++) {Store.deleteValue("delta"+i);}
        Store.deleteValue("deltaN");
    }
    function overlay(a,b,rows,parents,keys) {
        for (var i=0;i<keys.size();i++) {
            var key=keys[i],big=key.substring(0,1).equals("p"),slash=key.find("/");
            var x=key.substring(big ? 1 : 0,slash).toNumber()-a;
            var y=key.substring(slash+1,key.length()).toNumber()-b;
            if (x>=0 && x<96 && y>=0 && y<96) {
                if (big) {mark(parents,y/8,x/8,"1");}
                else {mark(rows,y,x,"1");}
            }
        }
    }
    function recent(a,b,rows,parents,queue) {
        var n=Store.getValue("deltaN");
        if (n!=null) {
            for (var i=0;i<n;i++) {overlay(a,b,rows,parents,Store.getValue("delta"+i));}
        }
        overlay(a,b,rows,parents,queue);
    }
    function mark(rows,j,i,s) {
        var row=rows[j];
        rows[j]=row.substring(0,i)+s+row.substring(i+s.length(),row.length());
    }
    function windowAt(a,b,rows,parents) {
        if (active==null) {return false;}
        var lo=b/8*16384+a/8,hi=lo+11*16384+11;
        for (var p=0;p<active[2];p++) {
            var e=Store.getValue("w"+active[0]+"-"+p) as Lang.Array or Null;
            if (e==null) {return false;}
            if (e[0]>hi) {break;}
            if (e[1]<lo) {continue;}
            var buf=e[2] as Lang.ByteArray;
            for (var j=0;j<buf.size();j+=12) {
                var id=buf[j]+256*buf[j+1]+65536*buf[j+2]+16777216*(buf[j+3]%16);
                if (id>hi) {break;}
                var x=id%16384-a/8,y=id/16384-b/8;
                if (x<0 || y<0 || x>=12 || y>=12) {continue;}
                if (buf[j+3]>=16) {mark(parents,y,x,"1");}
                for (var k=0;k<8;k++) {
                    var m=buf[j+4+k];
                    if (m!=0) {mark(rows,y*8+k,x*8,nib[m%16]+nib[m/16]);}
                }
            }
        }
        return true;
    }
}
