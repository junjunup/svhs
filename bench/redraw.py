import sys,time,math
w,h=96,22
sys.stdout.write('\x1b[?1049h\x1b[?25l')
for f in range(60):
    o='\x1b[H'
    for y in range(h):
        for x in range(w):
            v=int(127+127*math.sin(x/9+f/6)*math.cos(y/5+f/9)); o+=f'\x1b[48;5;{232+v*23//255}m '
        o+='\x1b[0m'+('\r\n' if y<h-1 else '')
    sys.stdout.write(o); sys.stdout.flush(); time.sleep(.05)
sys.stdout.write('\x1b[?25h\x1b[?1049l')
