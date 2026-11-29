import re

with open(r'C:\Users\varun\.gemini\antigravity\brain\d7ff88da-d30f-41d9-b8e0-cdf76e769f27\.system_generated\steps\3154\output.txt', 'r', encoding='utf-8', errors='ignore') as f:
    text = f.read()

crates = re.findall(r'Running unittests\s+src\\(?:lib|main)\.rs\s+\(.*?deps\\([a-zA-Z0-9_]+)-[^\)]+\)\s+running (\d+) tests?[\s\S]*?test result:\s+(\w+)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored', text)

print(f"{'Crate':<20} | {'Passed':<6} | {'Failed':<6} | {'Ignored':<7} | {'Total':<6}")
print("-" * 55)
total_passed = 0
for c, running_count, status, passed, failed, ignored in crates:
    p, f, ign = int(passed), int(failed), int(ignored)
    tot = p + f + ign
    total_passed += p
    print(f"{c:<20} | {p:<6} | {f:<6} | {ign:<7} | {tot:<6}")
print("-" * 55)
print(f"{'TOTAL':<20} | {total_passed:<6}")
