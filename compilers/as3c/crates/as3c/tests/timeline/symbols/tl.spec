implicit implicit.as
plug Ball
filename @/
script empty.as
base flash.display.MovieClip
include frame1 1 b1.as
include frame2 1 b2.as
include Ball 0 bct.as
end
plug sy_fla.Shape_1
filename @/
script empty.as
base flash.display.MovieClip
include frame1 1 s1.as
include Shape_1 0 sct.as
end
plug sy_fla.MainTimeline
filename @/
script empty.as
base flash.display.MovieClip
instance ball Ball
instance sh sy_fla.Shape_1
include frame1 1 f1.as
include MainTimeline 0 ct.as
end
