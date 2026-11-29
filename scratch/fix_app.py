with open("ide/crates/app/src/app.rs", "r", encoding="utf-8") as f:
    lines = f.readlines()

new_lines = []
skip = False
for i, line in enumerate(lines):
    if 'SerialMacro { label: "AT".into(), command: "AT' in line:
        new_lines.append('            SerialMacro { label: "AT".into(), command: "AT\\r\\n".into() },\n')
        new_lines.append('            SerialMacro { label: "PING".into(), command: "PING\\r\\n".into() },\n')
        new_lines.append('            SerialMacro { label: "RESET".into(), command: "RESET\\r\\n".into() },\n')
        new_lines.append('            SerialMacro { label: "HELP".into(), command: "HELP\\r\\n".into() },\n')
        skip = True
        continue
    if skip:
        if line.strip() == '];':
            skip = False
            new_lines.append(line)
        continue
    if line.strip() == 'impl EmbeddedIdeApp {' and i > 250:
        # Skip this duplicate impl EmbeddedIdeApp {
        continue
    new_lines.append(line)

with open("ide/crates/app/src/app.rs", "w", encoding="utf-8") as f:
    f.writelines(new_lines)

print("Cleanly fixed!")
