import hashlib

def test():
    data = b"Hello World"
    print("Python sha256:", hashlib.sha256(data).hexdigest())

test()
