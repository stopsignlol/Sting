from math import gcd

# name, contract, independent oracle, reference body, optional broken starter
TASKS = [
 ('stride','Return the number of bytes for x pixels of y bytes each, padded up to a multiple of four.',
  lambda x,y: -(-(x*y)//4)*4, 'return ((x*y+3)/4)*4;', 'return ((x*y)/4)*4;'),
 ('batch','Return how many batches of capacity y are required for x items. Return -1 for zero capacity.',
  lambda x,y: -(-x//y) if y else -1, 'if y == 0 { return -1; } return (x+y-1)/y;', 'if y == 0 { return 0; } return x/y;'),
 ('retry','Start at x. Double y times, saturating at 1000 even when y is zero.',
  lambda x,y:min(x<<y,1000), 'let mut n=x; let mut i=0; while i<y && n<1000 { n=n*2; i=i+1; } if n>1000 { return 1000; } return n;', None),
 ('gcd','Return the greatest common divisor of x and y. Define gcd(0,0) as 0.',
  gcd,'let mut a=x; let mut b=y; while b!=0 { let t=a%b; a=b; b=t; } return a;',None),
 ('window','Count how many integers in the inclusive range x through y are divisible by 7. Reversed ranges are empty. Include zero.',
  lambda x,y:sum(i%7==0 for i in range(x,y+1)), 'let mut n=0; let mut i=x; while i<=y { if i%7==0 { n=n+1; } i=i+1; } return n;', 'let mut n=0; let mut i=x; while i<y { if i%7==0 { n=n+1; } i=i+1; } return n;'),
 ('clock','Return how many minutes forward from minute x to minute y on a 1440-minute clock. Equal times give 0.',
  lambda x,y:(y-x)%1440,'return (1440+y-x)%1440;', 'return (y-x)%1440;'),
 ('digits','Count occurrences of decimal digit y in x. Zero has one digit. Return -1 if y exceeds 9.',
  lambda x,y:str(x).count(str(y)) if y<10 else -1,'if y>9 { return -1; } let mut a=x; let mut n=0; if a==0 && y==0 { return 1; } while a>0 { if a%10==y { n=n+1; } a=a/10; } return n;',None),
 ('bounds','A record starts at offset x in a 1024-byte frame. It has a 4-byte header and y payload bytes. Return the exclusive end or -1 if it does not fit.',
  lambda x,y:x+y+4 if x+y<=1020 else -1,'if x+y>1020 { return -1; } return x+y+4;',None)
]
PUBLIC=[(3,2),(0,1),(12,0),(7,7)]
EDGES=[(0,0),(1,0),(0,7),(1,1),(2,3),(7,14),(14,14),(999,9),(1001,0),(1020,0),(1021,0),(1019,1),(1439,1439),(1439,1),(1000,9),(333,3),(8,125)]
SIG='fn solve(x: i32, y: i32) -> i32'
def source(body):
    return SIG+' { '+body+' }'

# M65 decoders have different behavior for mismatched declared lengths.
BMP=[
    ('unchanged',0,0),('truncate to 77 bytes',2,3),('truncate to 53 bytes',2,2),
    ('append one zero byte',0,3),('change declared length to 77',8,3),
    ('change declared length to 79',2,3),('change width to 5',2,2),
    ('change height to 0',4,4),('change pixel offset to 10',7,7),
    ('change declared length to 55 and width to 0',4,3),
    ('change first byte to zero',1,1),('change declared length to 12',3,3)
]
