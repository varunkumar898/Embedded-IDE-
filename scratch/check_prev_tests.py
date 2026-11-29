import json

with open(r'C:\Users\varun\.gemini\antigravity\brain\d7ff88da-d30f-41d9-b8e0-cdf76e769f27\.system_generated\logs\transcript.jsonl', 'r', encoding='utf-8', errors='ignore') as f:
    for line in f:
        obj = json.loads(line)
        if obj.get('step_index') in [2928, 2956]:
            print(f"Step {obj.get('step_index')}:")
            content = obj.get('content', '')
            for l in content.splitlines():
                if 'passed' in l or 'test result' in l:
                    print('  ', l)
