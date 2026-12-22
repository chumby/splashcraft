implicit implicit.as
plug b_fla.MainTimeline
filename @/
script empty.as
base MyBase
include frame1 1 f1.as
include MainTimeline 0 ct.as
end
plug Sym
filename @/
script empty.as
base flash.display.Sprite
include frame1 1 s1.as
include Sym 0 ct.as
end
