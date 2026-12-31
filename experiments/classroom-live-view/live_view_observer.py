#!/usr/bin/env python3
"""Receive-only classroom visualization, generated from each live serial [view] line.

No signal to guest, no inference of omitted states, no interpolation. SVG coordinates
depict reported quantized values; host observation times are not guest timing.
"""
import argparse, base64, hashlib, html, json, math, re, sys, time
from pathlib import Path

VIEW=re.compile(rb'^\[view\] cyc\s*(\d{1,3}) \[([.|/\\]{31})\] x=(-?\d{1,10})/1000 th=(-?\d{1,10})/1000\r?\n?$')
CYCLES=list(range(0,300,12))
def digest(b): return hashlib.sha256(b).hexdigest()
def parse(line):
    if not line.startswith(b'[view]'): return None
    m=VIEW.fullmatch(line)
    if m is None: raise ValueError('malformed view record')
    cycle,track,x,theta=m.groups()
    cycle,x,theta=map(int,(cycle,x,theta))
    if cycle not in CYCLES or track.count(b'.')!=30:
        raise ValueError('unexpected classroom sample or track marker')
    if not (-2**31<=x<2**31 and -2**31<=theta<2**31):
        raise ValueError('invalid printed signed 32-bit values')
    return (cycle,x,theta)

def frame(cycle,x,theta,elapsed_ns,source):
    # A fixed, illustrative 960 x 540 camera; exact reported position and radian angle.
    # If a coordinate lies outside the viewport it is cropped, never clamped in data.
    px=480+240*(x/1000); pivot=350; length=176
    tipx=px+length*math.sin(theta/1000);tipy=pivot-length*math.cos(theta/1000)
    def fmt(v): return f'{v:.4f}'
    track=html.escape(source.decode('ascii').strip())
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="960" height="540" viewBox="0 0 960 540">
<rect width="960" height="540" fill="#081629"/>
<text x="30" y="42" fill="#e9f7ff" font-family="sans-serif" font-size="27">Classroom virtual cartpole | live received sample</text>
<text x="30" y="72" fill="#9bb9d2" font-family="sans-serif" font-size="17">Graphical observer: reported samples only; no interpolation or real-time claim</text>
<rect x="24" y="96" width="912" height="316" rx="12" fill="#132941"/>
<clipPath id="viewport"><rect x="24" y="96" width="912" height="316" rx="12"/></clipPath>
<g clip-path="url(#viewport)">
<line x1="56" y1="371" x2="904" y2="371" stroke="#7492a9" stroke-width="3"/>
<line x1="480" y1="120" x2="480" y2="371" stroke="#526f87" stroke-width="1" stroke-dasharray="6 7"/>
<text x="488" y="139" fill="#9bb9d2" font-family="sans-serif" font-size="14">x = 0 reference</text>
<line x1="{fmt(px)}" y1="{pivot}" x2="{fmt(tipx)}" y2="{fmt(tipy)}" stroke="#f8d67c" stroke-width="10" stroke-linecap="round"/>
<circle cx="{fmt(tipx)}" cy="{fmt(tipy)}" r="12" fill="#ffba72"/>
<rect x="{fmt(px-42)}" y="350" width="84" height="32" rx="7" fill="#60cdda"/>
<circle cx="{fmt(px-24)}" cy="382" r="10" fill="#0b1623" stroke="#aebdd2" stroke-width="3"/>
<circle cx="{fmt(px+24)}" cy="382" r="10" fill="#0b1623" stroke="#aebdd2" stroke-width="3"/>
</g>
<text x="30" y="448" fill="#edf7ff" font-family="monospace" font-size="19">Guest reported cycle: {cycle:03d}  |  x: {x/1000:+.3f}  |  angle: {theta/1000:+.3f} rad</text>
<text x="30" y="478" fill="#a6c4db" font-family="monospace" font-size="15">Observer host clock: {elapsed_ns/1e9:.6f} s after observer start (buffered serial)</text>
<text x="30" y="505" fill="#a6c4db" font-family="monospace" font-size="14">{track}</text>
<text x="30" y="530" fill="#a6c4db" font-family="sans-serif" font-size="13">Contemporaneous frame from actual line, illustrative viewport; no hardware; no safety or timing proof</text>
</svg>'''.encode()

def observe(out):
    out.mkdir(mode=0o700,parents=True,exist_ok=False)
    start=time.monotonic_ns(); errors=[]; seen=[]; raw_hash=hashlib.sha256(); n=0; b=0
    with (out/'frame-manifest.jsonl').open('x') as receipt, (out/'observer-ingress.raw.log').open('xb') as ingress:
        for line in iter(sys.stdin.buffer.readline,b''):
            now=time.monotonic_ns()-start
            raw_hash.update(line);n+=1;b+=len(line);ingress.write(line);ingress.flush()
            try:
                result=parse(line)
                if result is not None:
                    cycle,x,theta=result
                    pos=len(seen)
                    if pos>=len(CYCLES) or cycle!=CYCLES[pos]:
                        raise ValueError('unexpected or duplicate/missing sample order')
                    name=f'frame-{pos:03d}.svg'
                    data=frame(cycle,x,theta,now,line)
                    (out/name).write_bytes(data)
                    receipt.write(json.dumps({'file':name,'source_line_index':n-1,'cycle':cycle,'x_milli':x,'theta_millirad':theta,
                     'observer_elapsed_ns':now,'source_line_sha256':digest(line),'svg_sha256':digest(data)})+'\n');receipt.flush()
                    seen.append(cycle)
            except (ValueError,UnicodeError) as e:
                errors.append({'line_index':n-1,'error':str(e)})
            # Keep draining and forward original bytes even on malformed input.
            sys.stdout.buffer.write(line);sys.stdout.buffer.flush()
    if seen!=CYCLES:errors.append({'error':'incomplete exact view sample series','observed':seen})
    result={'scope':'receive-only virtual classroom observer; SVG created while serial records arrive, no interpolated states',
        'view_frames':len(seen),'expected_frames':len(CYCLES),'lines':n,'bytes':b,'raw_sha256':raw_hash.hexdigest(),'errors':errors}
    (out/'observer-receipt.json').write_text(json.dumps(result,indent=2)+'\n')
    return not errors

def verify(out,capture):
    # Independent accounting: extract literal source records from actual capture, verify exact hashes and frame bytes.
    raw=(capture/'serial.raw.log').read_bytes()
    obs=[json.loads(x) for x in (capture/'serial-observation.jsonl').read_text().splitlines()]
    source=[base64.b64decode(x['bytes_base64']) for x in obs]
    assert b''.join(source)==raw
    assert [x['sequence'] for x in obs]==list(range(len(obs)))
    assert (out/'observer-ingress.raw.log').read_bytes()==raw
    rec=json.loads((out/'observer-receipt.json').read_text())
    assert not rec['errors'] and rec['raw_sha256']==digest(raw) and rec['lines']==len(source) and rec['bytes']==len(raw)
    actual=[(i,x) for i,x in enumerate(source) if x.startswith(b'[view]')]
    manifests=[json.loads(s) for s in (out/'frame-manifest.jsonl').read_text().splitlines()]
    assert len(manifests)==len(actual)==25
    cycles=[]
    for j,((index,line),entry) in enumerate(zip(actual,manifests)):
        # Separate extraction based on literal delimiters; no reuse of observer regex.
        left,tail=line.rstrip(b'\r\n').split(b' x=')
        cycle=int(left.split(b'cyc',1)[1].split(b' [',1)[0])
        v,th=tail.split(b'/1000 th=')
        assert th.endswith(b'/1000')
        x=int(v);theta=int(th[:-5])
        assert [entry['cycle'],entry['x_milli'],entry['theta_millirad']]==[cycle,x,theta]
        assert entry['source_line_index']==index and entry['source_line_sha256']==digest(line)
        assert entry['file']==f'frame-{j:03d}.svg'
        data=(out/entry['file']).read_bytes()
        assert entry['svg_sha256']==digest(data)
        assert data==frame(cycle,x,theta,entry['observer_elapsed_ns'],line)
        cycles.append(cycle)
    assert cycles==list(range(0,300,12))
    assert all(a['observer_elapsed_ns']<=b['observer_elapsed_ns'] for a,b in zip(manifests,manifests[1:]))
    assert sorted(x.name for x in out.glob('frame-*.svg'))==[x['file'] for x in manifests]
    receipt={'accepted':True,'exact_frames':25,'raw_sha256':digest(raw),'raw_bytes':len(raw),'matched_capture_lines':len(source),
             'first_cycle':cycles[0],'last_cycle':cycles[-1],
             'first_observer_elapsed_ns':manifests[0]['observer_elapsed_ns'],'last_observer_elapsed_ns':manifests[-1]['observer_elapsed_ns'],
             'scope':'actual observer ingress equals raw capture; individual frames match quantized view records and recorded host-observer times; no guest timing proof'}
    (out/'independent-frame-verification.json').write_text(json.dumps(receipt,indent=2)+'\n')
    print(json.dumps(receipt))

def selftest():
    good=b'[view] cyc  0 [...............|...............] x=0/1000 th=48/1000\r\n'
    assert parse(good)==(0,0,48)
    invalid=[good.replace(b' x=0',b' x=oops'),good.replace(b' th=48',b' th=NaN'),good.replace(b'cyc  0',b'cyc  1'),good.replace(b'|',b'.'),good.replace(b'48/1000',b'48/100'),good.replace(b' x=0',b' x=2147483648'),good[:-4],good+b'junk']
    for line in invalid:
        try: parse(line)
        except ValueError: continue
        raise AssertionError('malformed synthetic control was accepted')
    assert parse(b'[brain] unrelated\n') is None
    assert len(frame(0,0,48,0,good))>100
    print('synthetic parser selftest: positive 1; malformed controls rejected 8; unrelated ignored 1')

if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('--out',type=Path)
    p.add_argument('--verify-capture',type=Path)
    p.add_argument('--selftest',action='store_true')
    a=p.parse_args()
    if a.selftest:selftest()
    elif a.out and a.verify_capture:verify(a.out,a.verify_capture)
    elif a.out:raise SystemExit(0 if observe(a.out) else 1)
    else:p.error('Specify --selftest or --out')
