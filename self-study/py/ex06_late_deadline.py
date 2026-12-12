# Ex06: loop reflex ช้าเกิน deadline แต่ไม่มีใครรู้
import time
deadline = 0.002
start = time.perf_counter()
total = 0
for i in range(200000):
    total += i
elapsed = time.perf_counter() - start
print(f"elapsed={elapsed:.4f}s deadline={deadline}s late={elapsed > deadline}")
