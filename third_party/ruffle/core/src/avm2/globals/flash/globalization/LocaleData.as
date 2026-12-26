package flash.globalization {
    // SplashCraft: what the formatters know of a locale, as a script
    // wrote it from what the legacy player's formatters give.
    [API("667")]
    internal final class LocaleData {
        private static const ROWS:Array = [
            "en-US|.|,|USD|$|0|0|2|0|MMMM d, yyyy|MMM d, yyyy|M/d/yy|h:mm:ss a z|h:mm:ss a|h:mm a|January;February;March;April;May;June;July;August;September;October;November;December|Jan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec|Sunday;Monday;Tuesday;Wednesday;Thursday;Friday;Saturday|Sun;Mon;Tue;Wed;Thu;Fri;Sat|S;M;T;W;T;F;S",
            "en-GB|.|,|GBP|\u00a3|0|1|2|1|d MMMM yyyy|d MMM yyyy|dd/MM/yyyy|HH:mm:ss z|HH:mm:ss|HH:mm|January;February;March;April;May;June;July;August;September;October;November;December|Jan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec|Sunday;Monday;Tuesday;Wednesday;Thursday;Friday;Saturday|Sun;Mon;Tue;Wed;Thu;Fri;Sat|S;M;T;W;T;F;S",
            "de-DE|,|.|EUR|\u20ac|3|8|2|1|d. MMMM yyyy|dd.MM.yyyy|dd.MM.yy|HH:mm:ss z|HH:mm:ss|HH:mm|Januar;Februar;M\u00e4rz;April;Mai;Juni;Juli;August;September;Oktober;November;Dezember|Jan;Feb;Mrz;Apr;Mai;Jun;Jul;Aug;Sep;Okt;Nov;Dez|Sonntag;Montag;Dienstag;Mittwoch;Donnerstag;Freitag;Samstag|So;Mo;Di;Mi;Do;Fr;Sa|S;M;D;M;D;F;S",
            "de-CH|.|'|CHF|SFr.|2|2|2|1|d. MMMM yyyy|dd.MM.yyyy|dd.MM.yy|HH:mm:ss z|HH:mm:ss|HH:mm|Januar;Februar;M\u00e4rz;April;Mai;Juni;Juli;August;September;Oktober;November;Dezember|Jan;Feb;Mrz;Apr;Mai;Jun;Jul;Aug;Sep;Okt;Nov;Dez|Sonntag;Montag;Dienstag;Mittwoch;Donnerstag;Freitag;Samstag|So;Mo;Di;Mi;Do;Fr;Sa|S;M;D;M;D;F;S",
            "fr-FR|,|\u00a0|EUR|\u20ac|3|8|2|1|d MMMM yyyy|d MMM yy|dd/MM/yy|HH:mm:ss z|HH:mm:ss|HH:mm|janvier;f\u00e9vrier;mars;avril;mai;juin;juillet;ao\u00fbt;septembre;octobre;novembre;d\u00e9cembre|janv.;f\u00e9vr.;mars;avr.;mai;juin;juil.;ao\u00fbt;sept.;oct.;nov.;d\u00e9c.|dimanche;lundi;mardi;mercredi;jeudi;vendredi;samedi|dim.;lun.;mar.;mer.;jeu.;ven.;sam.|D;L;M;M;J;V;S",
            "fr-CA|,|\u00a0|CAD|$|3|4|2|0|d MMMM yyyy|yy-MM-dd|yy-MM-dd|HH:mm:ss z|HH:mm:ss|HH:mm|janvier;f\u00e9vrier;mars;avril;mai;juin;juillet;ao\u00fbt;septembre;octobre;novembre;d\u00e9cembre|janv.;f\u00e9vr.;mars;avr.;mai;juin;juil.;ao\u00fbt;sept.;oct.;nov.;d\u00e9c.|dimanche;lundi;mardi;mercredi;jeudi;vendredi;samedi|dim.;lun.;mar.;mer.;jeu.;ven.;sam.|D;L;M;M;J;V;S",
            "es-ES|,|.|EUR|\u20ac|3|8|2|1|d' de 'MMMM' de 'yyyy|dd/MM/yyyy|dd/MM/yy|HH:mm:ss z|H:mm:ss|H:mm|enero;febrero;marzo;abril;mayo;junio;julio;agosto;septiembre;octubre;noviembre;diciembre|ene;feb;mar;abr;may;jun;jul;ago;sep;oct;nov;dic|domingo;lunes;martes;mi\u00e9rcoles;jueves;viernes;s\u00e1bado|dom;lun;mar;mi\u00e9;jue;vie;s\u00e1b|D;L;M;M;J;V;S",
            "es-MX|.|,|MXN|$|0|0|2|1|d' de 'MMMM' de 'yyyy|dd/MM/yyyy|dd/MM/yy|hh:mm:ss a z|hh:mm:ss a|hh:mm a|enero;febrero;marzo;abril;mayo;junio;julio;agosto;septiembre;octubre;noviembre;diciembre|ene;feb;mar;abr;may;jun;jul;ago;sep;oct;nov;dic|domingo;lunes;martes;mi\u00e9rcoles;jueves;viernes;s\u00e1bado|dom;lun;mar;mi\u00e9;jue;vie;s\u00e1b|D;L;M;M;J;V;S",
            "it-IT|,|.|EUR|\u20ac|2|9|2|1|dd MMMM yyyy|dd/MMM/yy|dd/MM/yy|H:mm:ss z|HH:mm:ss|HH:mm|gennaio;febbraio;marzo;aprile;maggio;giugno;luglio;agosto;settembre;ottobre;novembre;dicembre|gen;feb;mar;apr;mag;giu;lug;ago;set;ott;nov;dic|domenica;luned\u00ec;marted\u00ec;mercoled\u00ec;gioved\u00ec;venerd\u00ec;sabato|dom;lun;mar;mer;gio;ven;sab|D;L;M;M;G;V;S",
            "nl-NL|,|.|EUR|\u20ac|2|11|2|1|d MMMM yyyy|d MMM yyyy|dd-MM-yy|HH:mm:ss z|HH:mm:ss|HH:mm|januari;februari;maart;april;mei;juni;juli;augustus;september;oktober;november;december|jan;feb;mrt;apr;mei;jun;jul;aug;sep;okt;nov;dec|zondag;maandag;dinsdag;woensdag;donderdag;vrijdag;zaterdag|zo;ma;di;wo;do;vr;za|Z;M;D;W;D;V;Z",
            "pt-BR|,|.|BRL|R$|2|9|2|1|d' de 'MMMM' de 'yyyy|dd/MM/yyyy|dd/MM/yy|H'h'm'min's's' z|HH:mm:ss|HH:mm|janeiro;fevereiro;mar\u00e7o;abril;maio;junho;julho;agosto;setembro;outubro;novembro;dezembro|jan;fev;mar;abr;mai;jun;jul;ago;set;out;nov;dez|domingo;segunda-feira;ter\u00e7a-feira;quarta-feira;quinta-feira;sexta-feira;s\u00e1bado|dom;seg;ter;qua;qui;sex;s\u00e1b|D;S;T;Q;Q;S;S",
            "pt-PT|,|.|EUR|\u20ac|3|8|2|1|d' de 'MMMM' de 'yyyy|yyyy/MM/dd|yy/MM/dd|HH:mm:ss z|HH:mm:ss|HH:mm|janeiro;fevereiro;mar\u00e7o;abril;maio;junho;julho;agosto;setembro;outubro;novembro;dezembro|jan;fev;mar;abr;mai;jun;jul;ago;set;out;nov;dez|domingo;segunda-feira;ter\u00e7a-feira;quarta-feira;quinta-feira;sexta-feira;s\u00e1bado|dom;seg;ter;qua;qui;sex;s\u00e1b|D;S;T;Q;Q;S;S",
            "sv-SE|,|\u00a0|SEK|kr|2|9|2|1|EEE d MMM yyyy|d MMM yyyy|yyyy-MM-dd|HH.mm.ss z|HH.mm.ss|HH.mm|januari;februari;mars;april;maj;juni;juli;augusti;september;oktober;november;december|jan;feb;mar;apr;maj;jun;jul;aug;sep;okt;nov;dec|s\u00f6ndag;m\u00e5ndag;tisdag;onsdag;torsdag;fredag;l\u00f6rdag|s\u00f6;m\u00e5;ti;on;to;fr;l\u00f6|S;M;T;O;T;F;L",
            "da-DK|,|.|DKK|kr|2|12|2|1|d. MMM yyyy|dd/MM/yyyy|dd/MM/yy|HH.mm.ss z|HH.mm.ss|HH.mm|januar;februar;marts;april;maj;juni;juli;august;september;oktober;november;december|jan;feb;mar;apr;maj;jun;jul;aug;sep;okt;nov;dec|s\u00f8ndag;mandag;tirsdag;onsdag;torsdag;fredag;l\u00f8rdag|s\u00f8n;man;tir;ons;tor;fre;l\u00f8r|S;M;T;O;T;F;L",
            "nb-NO|,|\u00a0|NOK|kr|3|8|2|1|d. MMMM yyyy|d. MMM. yyyy|dd.MM.yy|HH.mm.ss z|HH.mm.ss|HH.mm|januar;februar;mars;april;mai;juni;juli;august;september;oktober;november;desember|jan.;feb.;mars;april;mai;juni;juli;aug.;sep.;okt.;nov.;des.|s\u00f8ndag;mandag;tirsdag;onsdag;torsdag;fredag;l\u00f8rdag|s\u00f8.;ma.;ti.;on.;to.;fr.;l\u00f8.|S;M;T;O;T;F;L",
            "fi-FI|,|\u00a0|EUR|\u20ac|3|8|2|1|d. MMMM'ta 'yyyy|d.M.yyyy|d.M.yyyy|'klo 'H.mm.ss|H.mm.ss|H.mm|tammikuu;helmikuu;maaliskuu;huhtikuu;toukokuu;kes\u00e4kuu;hein\u00e4kuu;elokuu;syyskuu;lokakuu;marraskuu;joulukuu|tammi;helmi;maalis;huhti;touko;kes\u00e4;hein\u00e4;elo;syys;loka;marras;joulu|sunnuntai;maanantai;tiistai;keskiviikko;torstai;perjantai;lauantai|su;ma;ti;ke;to;pe;la|S;M;T;K;T;P;L",
            "pl-PL|,|\u00a0|PLN|z\u0142|3|8|2|1|d MMMM yyyy|yyyy-MM-dd|yy-MM-dd|HH:mm:ss z|HH:mm:ss|HH:mm|stycznia;lutego;marca;kwietnia;maja;czerwca;lipca;sierpnia;wrze\u015bnia;pa\u017adziernika;listopada;grudnia|stycznia;lut;mar;kwietnia;maja;czerwca;lip;sie;wrze\u015bnia;pa\u017adziernika;listopada;grudnia|niedziela;poniedzia\u0142ek;wtorek;\u015broda;czwartek;pi\u0105tek;sobota|niedz.;pon.;wt.;\u015br.;czw.;pt.;sob.|N;P;W;\u015a;C;P;S",
            "cs-CZ|,|\u00a0|CZK|K\u010d|3|8|2|1|d. MMMM yyyy|d.M.yyyy|d.M.yy|HH:mm:ss z|H:mm:ss|H:mm|ledna;\u00fanora;b\u0159ezna;dubna;kv\u011btna;\u010dervna;\u010dervence;srpna;z\u00e1\u0159\u00ed;\u0159\u00edjna;listopadu;prosince|ledna;\u00fano;b\u0159e;dub;kv\u011btna;\u010dervna;\u010dervence;srp;z\u00e1\u0159\u00ed;\u0159\u00edj;lis;prosince|ned\u011ble;pond\u011bl\u00ed;\u00fater\u00fd;st\u0159eda;\u010dtvrtek;p\u00e1tek;sobota|ne;po;\u00fat;st;\u010dt;p\u00e1;so|N;P;\u00da;S;\u010c;P;S",
            "hu-HU|,|\u00a0|HUF|Ft|3|8|2|1|yyyy. MMMM d.|yyyy.MM.dd.|yyyy.MM.dd.|H:mm:ss z|H:mm:ss|H:mm|janu\u00e1r;febru\u00e1r;m\u00e1rcius;\u00e1prilis;m\u00e1jus;j\u00fanius;j\u00falius;augusztus;szeptember;okt\u00f3ber;november;december|jan.;febr.;m\u00e1rc.;\u00e1pr.;m\u00e1j.;j\u00fan.;j\u00fal.;aug.;szept.;okt.;nov.;dec.|vas\u00e1rnap;h\u00e9tf\u0151;kedd;szerda;cs\u00fct\u00f6rt\u00f6k;p\u00e9ntek;szombat|V;H;K;Sze;Cs;P;Szo|V;H;K;S;C;P;S",
            "tr-TR|,|.|TRY|TRY|2|9|2|1|dd MMMM yyyy EEEE|dd.MMM.yyyy|dd.MM.yyyy|HH:mm:ss z|HH:mm:ss|HH:mm|Ocak;\u015eubat;Mart;Nisan;May\u0131s;Haziran;Temmuz;A\u011fustos;Eyl\u00fcl;Ekim;Kas\u0131m;Aral\u0131k|Oca;\u015eub;Mar;Nis;May;Haz;Tem;A\u011fu;Eyl;Eki;Kas;Ara|Pazar;Pazartesi;Sal\u0131;\u00c7ar\u015famba;Per\u015fembe;Cuma;Cumartesi|Paz;Pzt;Sal;\u00c7ar;Per;Cum;Cmt|P;P;S;\u00c7;P;C;C",
            "ru-RU|,|\u00a0|RUB|\u0440\u0443\u0431.|1|5|2|1|d MMMM yyyy\u00a0'\u0433.'|dd.MM.yyyy|dd.MM.yy|H:mm:ss z|H:mm:ss|H:mm|\u044f\u043d\u0432\u0430\u0440\u044f;\u0444\u0435\u0432\u0440\u0430\u043b\u044f;\u043c\u0430\u0440\u0442\u0430;\u0430\u043f\u0440\u0435\u043b\u044f;\u043c\u0430\u044f;\u0438\u044e\u043d\u044f;\u0438\u044e\u043b\u044f;\u0430\u0432\u0433\u0443\u0441\u0442\u0430;\u0441\u0435\u043d\u0442\u044f\u0431\u0440\u044f;\u043e\u043a\u0442\u044f\u0431\u0440\u044f;\u043d\u043e\u044f\u0431\u0440\u044f;\u0434\u0435\u043a\u0430\u0431\u0440\u044f|\u044f\u043d\u0432.;\u0444\u0435\u0432\u0440.;\u043c\u0430\u0440\u0442\u0430;\u0430\u043f\u0440.;\u043c\u0430\u044f;\u0438\u044e\u043d\u044f;\u0438\u044e\u043b\u044f;\u0430\u0432\u0433.;\u0441\u0435\u043d\u0442.;\u043e\u043a\u0442.;\u043d\u043e\u044f\u0431.;\u0434\u0435\u043a.|\u0432\u043e\u0441\u043a\u0440\u0435\u0441\u0435\u043d\u044c\u0435;\u043f\u043e\u043d\u0435\u0434\u0435\u043b\u044c\u043d\u0438\u043a;\u0432\u0442\u043e\u0440\u043d\u0438\u043a;\u0441\u0440\u0435\u0434\u0430;\u0447\u0435\u0442\u0432\u0435\u0440\u0433;\u043f\u044f\u0442\u043d\u0438\u0446\u0430;\u0441\u0443\u0431\u0431\u043e\u0442\u0430|\u0412\u0441;\u041f\u043d;\u0412\u0442;\u0421\u0440;\u0427\u0442;\u041f\u0442;\u0421\u0431|\u0412;\u041f;\u0412;\u0421;\u0427;\u041f;\u0421",
            "el-GR|,|.|EUR|\u20ac|1|1|2|1|dd MMMM yyyy|dd MMM yyyy|dd/MM/yyyy|h:mm:ss a z|h:mm:ss a|h:mm a|\u0399\u03b1\u03bd\u03bf\u03c5\u03b1\u03c1\u03af\u03bf\u03c5;\u03a6\u03b5\u03b2\u03c1\u03bf\u03c5\u03b1\u03c1\u03af\u03bf\u03c5;\u039c\u03b1\u03c1\u03c4\u03af\u03bf\u03c5;\u0391\u03c0\u03c1\u03b9\u03bb\u03af\u03bf\u03c5;\u039c\u03b1\u0390\u03bf\u03c5;\u0399\u03bf\u03c5\u03bd\u03af\u03bf\u03c5;\u0399\u03bf\u03c5\u03bb\u03af\u03bf\u03c5;\u0391\u03c5\u03b3\u03bf\u03cd\u03c3\u03c4\u03bf\u03c5;\u03a3\u03b5\u03c0\u03c4\u03b5\u03bc\u03b2\u03c1\u03af\u03bf\u03c5;\u039f\u03ba\u03c4\u03c9\u03b2\u03c1\u03af\u03bf\u03c5;\u039d\u03bf\u03b5\u03bc\u03b2\u03c1\u03af\u03bf\u03c5;\u0394\u03b5\u03ba\u03b5\u03b|\u0399\u03b1\u03bd;\u03a6\u03b5\u03b2;\u039c\u03b1\u03c1;\u0391\u03c0\u03c1;\u039c\u03b1\u03ca;\u0399\u03bf\u03c5\u03bd;\u0399\u03bf\u03c5\u03bb;\u0391\u03c5\u03b3;\u03a3\u03b5\u03c0;\u039f\u03ba\u03c4;\u039d\u03bf\u03b5;\u0394\u03b5\u03ba|\u039a\u03c5\u03c1\u03b9\u03b1\u03ba\u03ae;\u0394\u03b5\u03c5\u03c4\u03ad\u03c1\u03b1;\u03a4\u03c1\u03af\u03c4\u03b7;\u03a4\u03b5\u03c4\u03ac\u03c1\u03c4\u03b7;\u03a0\u03ad\u03bc\u03c0\u03c4\u03b7;\u03a0\u03b1\u03c1\u03b1\u03c3\u03ba\u03b5\u03c5\u03ae;\u03a3\u03ac\u03b2\u03b2\u03b1\u03c4\u03bf|\u039a\u03c5\u03c1;\u0394\u03b5\u03c5;\u03a4\u03c1\u03b9;\u03a4\u03b5\u03c4;\u03a0\u03b5\u03bc;\u03a0\u03b1\u03c1;\u03a3\u03b1\u03b2|\u039a;\u0394;\u03a4;\u03a4;\u03a0;\u03a0;\u03a3",
            "ja-JP|.|,|JPY|\uffe5|0|1|0|0|yyyy'\u5e74'M'\u6708'd'\u65e5'|yyyy/MM/dd|yy/MM/dd|H:mm:ss:z|H:mm:ss|H:mm|1 \u6708;2 \u6708;3 \u6708;4 \u6708;5 \u6708;6 \u6708;7 \u6708;8 \u6708;9 \u6708;10 \u6708;11 \u6708;12 \u6708|1 \u6708;2 \u6708;3 \u6708;4 \u6708;5 \u6708;6 \u6708;7 \u6708;8 \u6708;9 \u6708;10 \u6708;11 \u6708;12 \u6708|\u65e5\u66dc\u65e5;\u6708\u66dc\u65e5;\u706b\u66dc\u65e5;\u6c34\u66dc\u65e5;\u6728\u66dc\u65e5;\u91d1\u66dc\u65e5;\u571f\u66dc\u65e5|\u65e5;\u6708;\u706b;\u6c34;\u6728;\u91d1;\u571f|\u65e5;\u6708;\u706b;\u6c34;\u6728;\u91d1;\u571f",
            "ko-KR|.|,|KRW|\uffe6|0|1|0|0|yyyy'\ub144' M'\uc6d4' d'\uc77c'|yyyy. MM. dd|yy. MM. dd|a hh'\uc2dc' mm'\ubd84' ss'\ucd08'|a h:mm:ss|a h:mm|1\uc6d4;2\uc6d4;3\uc6d4;4\uc6d4;5\uc6d4;6\uc6d4;7\uc6d4;8\uc6d4;9\uc6d4;10\uc6d4;11\uc6d4;12\uc6d4|1\uc6d4;2\uc6d4;3\uc6d4;4\uc6d4;5\uc6d4;6\uc6d4;7\uc6d4;8\uc6d4;9\uc6d4;10\uc6d4;11\uc6d4;12\uc6d4|\uc77c\uc694\uc77c;\uc6d4\uc694\uc77c;\ud654\uc694\uc77c;\uc218\uc694\uc77c;\ubaa9\uc694\uc77c;\uae08\uc694\uc77c;\ud1a0\uc694\uc77c|\uc77c;\uc6d4;\ud654;\uc218;\ubaa9;\uae08;\ud1a0|\uc77c;\uc6d4;\ud654;\uc218;\ubaa9;\uae08;\ud1a0",
            "zh-CN|.|,|CNY|\uffe5|0|1|2|0|yyyy'\u5e74'M'\u6708'd'\u65e5'|yyyy-M-d|yy-M-d|ahh'\u65f6'mm'\u5206'ss'\u79d2'|ahh:mm:ss|ah:mm|\u4e00\u6708;\u4e8c\u6708;\u4e09\u6708;\u56db\u6708;\u4e94\u6708;\u516d\u6708;\u4e03\u6708;\u516b\u6708;\u4e5d\u6708;\u5341\u6708;\u5341\u4e00\u6708;\u5341\u4e8c\u6708|\u4e00\u6708;\u4e8c\u6708;\u4e09\u6708;\u56db\u6708;\u4e94\u6708;\u516d\u6708;\u4e03\u6708;\u516b\u6708;\u4e5d\u6708;\u5341\u6708;\u5341\u4e00\u6708;\u5341\u4e8c\u6708|\u661f\u671f\u65e5;\u661f\u671f\u4e00;\u661f\u671f\u4e8c;\u661f\u671f\u4e09;\u661f\u671f\u56db;\u661f\u671f\u4e94;\u661f\u671f\u516d|\u5468\u65e5;\u5468\u4e00;\u5468\u4e8c;\u5468\u4e09;\u5468\u56db;\u5468\u4e94;\u5468\u516d|\u65e5;\u4e00;\u4e8c;\u4e09;\u56db;\u4e94;\u516d",
            "zh-TW|.|,|TWD|NT$|0|1|2|0|yyyy'\u5e74'M'\u6708'd'\u65e5'|yyyy/M/d|yyyy/M/d|ahh'\u6642'mm'\u5206'ss'\u79d2'|a h:mm:ss|a h:mm|\u4e00\u6708;\u4e8c\u6708;\u4e09\u6708;\u56db\u6708;\u4e94\u6708;\u516d\u6708;\u4e03\u6708;\u516b\u6708;\u4e5d\u6708;\u5341\u6708;\u5341\u4e00\u6708;\u5341\u4e8c\u6708|\u4e00\u6708;\u4e8c\u6708;\u4e09\u6708;\u56db\u6708;\u4e94\u6708;\u516d\u6708;\u4e03\u6708;\u516b\u6708;\u4e5d\u6708;\u5341\u6708;\u5341\u4e00\u6708;\u5341\u4e8c\u6708|\u661f\u671f\u65e5;\u661f\u671f\u4e00;\u661f\u671f\u4e8c;\u661f\u671f\u4e09;\u661f\u671f\u56db;\u661f\u671f\u4e94;\u661f\u671f\u516d|\u9031\u65e5;\u9031\u4e00;\u9031\u4e8c;\u9031\u4e09;\u9031\u56db;\u9031\u4e94;\u9031\u516d|\u65e5;\u4e00;\u4e8c;\u4e09;\u56db;\u4e94;\u516d"
        ];

        internal var status:String = LastOperationStatus.NO_ERROR;
        internal var name:String;
        internal var decimal:String;
        internal var group:String;
        internal var currency:String;
        internal var symbol:String;
        internal var positive:uint;
        internal var negative:uint;
        internal var currencyDigits:int;
        internal var firstWeekday:int;
        internal var dates:Object;
        internal var times:Object;
        internal var months:Array;
        internal var shortMonths:Array;
        internal var weekdays:Array;
        internal var shortWeekdays:Array;
        internal var narrowWeekdays:Array;

        public function LocaleData(requested:String) {
            if (requested == null) {
                Error.throwError(TypeError, 2007, "requestedLocaleIDName");
            }
            this.name = tidy(requested);
            var row:Array = find(this.name);
            if (!row) {
                var language:String = this.name.split("-")[0];
                row = find(language);
                if (row) {
                    this.status = LastOperationStatus.USING_FALLBACK_WARNING;
                    this.name = language;
                } else {
                    this.status = LastOperationStatus.USING_DEFAULT_WARNING;
                    row = ROWS[0].split("|");
                    this.name = row[0];
                }
            }
            this.decimal = row[1];
            this.group = row[2];
            this.currency = row[3];
            this.symbol = row[4];
            this.positive = row[5];
            this.negative = row[6];
            this.currencyDigits = row[7];
            this.firstWeekday = row[8];
            this.dates = {long: row[9], medium: row[10], short: row[11], none: ""};
            this.times = {long: row[12], medium: row[13], short: row[14], none: ""};
            this.months = row[15].split(";");
            this.shortMonths = row[16].split(";");
            this.weekdays = row[17].split(";");
            this.shortWeekdays = row[18].split(";");
            this.narrowWeekdays = row[19].split(";");
        }

        private static function find(name:String):Array {
            if (name == "" || name == LocaleID.DEFAULT) {
                name = "en-US";
            }
            // A language alone is its first country.
            for each (var text:String in ROWS) {
                if (text.indexOf(name + "|") == 0 || (name.indexOf("-") < 0 && text.indexOf(name + "-") == 0)) {
                    return text.split("|");
                }
            }
            return null;
        }

        // `DE_de@currency=EUR` is `de-DE`.
        internal static function tidy(name:String):String {
            var parts:Array = name.split("@")[0].replace(/_/g, "-").split("-");
            if (parts[0] == "i") {
                return parts.join("-");
            }
            for (var i:int = 0; i < parts.length; i++) {
                var part:String = parts[i];
                if (i == 0) {
                    parts[i] = part.toLowerCase();
                } else if (part.length == 4) {
                    parts[i] = part.charAt(0).toUpperCase() + part.substr(1).toLowerCase();
                } else {
                    parts[i] = part.toUpperCase();
                }
            }
            return parts.join("-");
        }

        internal static function names():Vector.<String> {
            var result:Vector.<String> = new Vector.<String>();
            for each (var text:String in ROWS) {
                result.push(text.substr(0, text.indexOf("|")));
            }
            return result;
        }
    }
}
