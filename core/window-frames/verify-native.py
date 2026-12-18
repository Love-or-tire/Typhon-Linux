import os,sys,time,subprocess,tempfile
from pathlib import Path
sys.path.insert(0,'/home/phuc/Applications/mac-titlebars/venv/lib/python3.14/site-packages')
from Xlib import X,display
from PIL import Image
base=Path(__file__).parent
server=subprocess.Popen(['Xvfb',':97','-screen','0','1024x768x24','-nolisten','tcp'],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
helper=None
try:
 time.sleep(.8)
 d=display.Display(':97');root=d.screen().root
 env=dict(os.environ,DISPLAY=':97',GDK_SCALE='1',XDG_CONFIG_HOME=tempfile.mkdtemp(prefix='frame-test-'),MUTTER_FRAMES_PLATFORM_LIBRARY='none')
 log=open(base/'isolated.log','w')
 helper=subprocess.Popen([str(base/'mutter-x11-frames-macos')],env=env,stdout=log,stderr=log)
 time.sleep(.8)
 w=root.create_window(20,20,500,300,0,d.screen().root_depth,X.InputOutput,X.CopyFromParent,background_pixel=0x222222)
 w.set_wm_name('Native frame verification');w.change_property(d.intern_atom('_MUTTER_NEEDS_FRAME'),d.intern_atom('CARDINAL'),32,[1]);w.map();d.sync()
 found=None
 for _ in range(30):
  for child in root.query_tree().children:
   p=child.get_full_property(d.intern_atom('_MUTTER_FRAME_FOR'),X.AnyPropertyType)
   if p is not None and list(p.value)==[w.id]:found=child;break
  if found:break
  time.sleep(.1)
 assert found,'No frame was created'
 found.configure(width=500,height=300);found.map();d.sync();time.sleep(1)
 g=found.get_geometry();r=found.get_image(0,0,g.width,min(100,g.height),X.ZPixmap,0xffffffff)
 Image.frombytes('RGB',(g.width,min(100,g.height)),r.data,'raw','BGRX').save(base/'isolated-frame.png')
 assert helper.poll() is None,'Helper exited'
 print('PASS: native frame created on isolated X server; screenshot saved')
finally:
 if helper is not None:helper.terminate();helper.wait(timeout=5)
 server.terminate();server.wait(timeout=5)
