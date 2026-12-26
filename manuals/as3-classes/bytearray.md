# ByteArray

`flash.utils.ByteArray`: any binary data, for reading files, building them, and sending them.

```as3
import flash.utils.ByteArray;

var b:ByteArray = new ByteArray();
b.writeInt(258);
trace(b.length, b.position, b[3]);

b.position = 0;
trace(b.readShort(), b.readShort(), b.bytesAvailable);
```

```text?output
4 4 2
0 258 0
```

Reading and writing go on at `position`, and move it. After writing, set it to 0 before you read.
`b[i]` reaches a single byte, 0 to 255, without moving it.

| Member | Is |
|---|---|
| `new ByteArray()` | An empty one |
| `length:uint` | The number of bytes. It grows as you write; setting it cuts off or adds zeros |
| `position:uint` | Where the next reading or writing happens |
| `bytesAvailable:uint` | How many follow (read only) |
| `endian:String` | The order of the bytes in a number: `Endian.BIG_ENDIAN`, the largest first, as it is at first, or `Endian.LITTLE_ENDIAN` |
| `clear():void` | Empties it and frees the memory (player 10) |
| `toString():String` | All of it read as UTF-8 text |
| `compress():void`, `uncompress():void` | Packs the contents, and the reverse, in the zlib format |
| `deflate():void`, `inflate():void` | The same without zlib's header (player 10) |
| `objectEncoding:uint`, `ByteArray.defaultObjectEncoding:uint` | The format of `writeObject()`: 3, or 0 for that of ActionScript 1.0 and 2.0; the second is the one new objects get (static) |

## Reading and writing

| Write | Read | Bytes |
|---|---|---|
| `writeBoolean(value:Boolean):void` | `readBoolean():Boolean` | 1 |
| `writeByte(value:int):void` | `readByte():int`, `readUnsignedByte():uint` | 1 |
| `writeShort(value:int):void` | `readShort():int`, `readUnsignedShort():uint` | 2 |
| `writeInt(value:int):void` | `readInt():int` | 4 |
| `writeUnsignedInt(value:uint):void` | `readUnsignedInt():uint` | 4 |
| `writeFloat(value:Number):void` | `readFloat():Number` | 4 |
| `writeDouble(value:Number):void` | `readDouble():Number` | 8 |
| `writeUTF(value:String):void` | `readUTF():String` | 2 for the length, then the text; at most 65535 |
| `writeUTFBytes(value:String):void` | `readUTFBytes(length:uint):String` | Only the text |
| `writeMultiByte(value:String, charSet:String):void` | `readMultiByte(length:uint, charSet:String):String` | The text in another encoding, such as `"iso-8859-1"` |
| `writeBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void` | `readBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void` | Copies from, into another; length 0 means all |
| `writeObject(object:*):void` | `readObject():*` | Any value, as below |

Reading more than there is throws an `EOFError`, number 2030.

```as3
import flash.utils.ByteArray;

var b:ByteArray = new ByteArray();
b.writeUTF("hé");
trace(b.length);
b.position = 0;
trace(b.readUTF());

var text:ByteArray = new ByteArray();
for (var i:int = 0; i < 100; i++) text.writeUTFBytes("again and again ");
var before:uint = text.length;
text.compress();
trace(before, text.length < 100);
text.uncompress();
trace(text.length);
```

```text?output
5
hé
1600 true
1600
```

## Objects

`writeObject()` stores numbers, texts, dates, arrays, plain objects, XML and byte arrays with all
that is in them. So it makes a full copy:

```as3
import flash.utils.ByteArray;

function copy(value:Object):Object {
  var b:ByteArray = new ByteArray();
  b.writeObject(value);
  b.position = 0;
  return b.readObject();
}
var first:Object = {list: [1, 2]};
var second:Object = copy(first);
second.list.push(3);
trace(first.list, "/", second.list);
```

```text?output
1,2 / 1,2,3
```

An object of your own class comes back as a plain object, unless you have named the class with
`flash.net.registerClassAlias("name", TheClass)`. Its public variables are stored. To decide
yourself what is stored, implement `flash.utils.IExternalizable`:
`writeExternal(output:IDataOutput):void` and `readExternal(input:IDataInput):void`.

`flash.utils.IDataInput` and `flash.utils.IDataOutput` are the interfaces with the reading and the
writing methods above. Sockets and `URLStream` have them too.

`flash.utils.Endian` has the constants `Endian.BIG_ENDIAN` (`"bigEndian"`) and
`Endian.LITTLE_ENDIAN` (`"littleEndian"`).
