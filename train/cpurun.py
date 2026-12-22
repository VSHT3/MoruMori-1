"""train.py's own main on the processor (cuda stubbed), printing a hash of every batch. STOP_AT=n: leave after n steps with a checkpoint, where the trainer writes its own."""
import sys, os, hashlib, contextlib, torch
torch.set_num_threads(2); d = sys.argv.pop(1); sys.path.insert(0, d)
class Ev:
    def __init__(s, *a, **k): pass
    def record(s): pass
    def synchronize(s): pass
torch.cuda.Event = Ev; torch.cuda.synchronize = lambda *a: None; torch.cuda.get_rng_state = torch.get_rng_state; torch.cuda.set_rng_state = torch.set_rng_state
s = open(d + "/train.py").read(); s = s.replace('device = "cuda"', 'device = "cpu"').replace("pin_memory=True", "pin_memory=False")
a = "        loss = step_on_card(step - first)\n"; assert s.count(a) == 1
e = "        if every and (step == steps"; assert s.count(e) == 1
s = s.replace(e, '        if step == int(os.environ.get("STOP_AT", -1)):\n            checkpoint(); print("STOPPED", step); sys.exit()\n' + e)
s = s.replace(a, '        print("BATCH", step, __import__("hashlib").md5(batch.numpy().tobytes()).hexdigest()[:12])\n' + a)
sys.argv[0] = d + "/train.py"; exec(compile(s, d + "/train.py", "exec"), {"__name__": "__main__", "__file__": d + "/train.py"})
