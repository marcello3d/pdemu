"""Sends one line to the Playdate and prints what it says: playdate-talk.py "version" [seconds] [stop at this text]
With "shot FILE.png" it saves what the Playdate shows. Needs nothing installed, except Pillow for the picture."""
import glob, os, select, sys, termios, time
what = sys.argv[1]
port = glob.glob('/dev/cu.usbmodemPDU*')
if not port:
    sys.exit('No Playdate found. Is it plugged in and unlocked?')
f = os.open(port[0], os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
a = termios.tcgetattr(f)
a[0] = a[1] = a[3] = 0
a[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
termios.tcsetattr(f, termios.TCSANOW, a)
shot = what.startswith('shot ')
os.write(f, b'\n' + (b'screen' if shot else what.encode()) + b'\n')
end = time.time() + float(sys.argv[2] if len(sys.argv) > 2 else 3)
stop = sys.argv[3].encode() if len(sys.argv) > 3 else None
b = b''
picture = lambda: b.partition(b'~screen:\n')[2][:12000]
while time.time() < end and not (stop and stop in b) and not (shot and len(picture()) == 12000):
    if select.select([f], [], [], 0.2)[0]:
        try:
            new = os.read(f, 8192)
            b += new
            if not shot:
                print(new.decode(errors='replace').replace('\r', ''), end='', flush=True)
        except BlockingIOError:
            time.sleep(0.02)
        except OSError:
            print('(the Playdate went away)')
            break
if shot:
    if len(picture()) < 12000:
        sys.exit('no picture came')
    from PIL import Image
    Image.frombytes('1', (400, 240), picture()).save(what[5:])
    print('saved', what[5:])
elif not b:
    print('(no answer)')
