# Between Players

From player 10 on movies can send data straight to each other, and from 10.1 on in groups, where
each passes on what it gets to its neighbours. All of it is in `flash.net`, runs over the protocol
RTMFP, and needs a server only so that the players find each other: `connect("rtmfp://...")`. In a
local network it can do without: `connect("rtmfp:")`.

SplashCraft's own player doesn't have it: `GroupSpecifier` isn't there and `NetGroup` does
nothing. What follows is a short overview.

## Two players

After connecting, `NetConnection` has these:

| Member | Is |
|---|---|
| `nearID:String` | This player's own name for others, 64 hexadecimal digits: send it to the other by some server (read only) |
| `farID:String` | The server's (read only) |
| `nearNonce:String`, `farNonce:String` | Numbers for this connection only, for checking who is who (read only) |
| `maxPeerConnections:uint` | How many others may connect; 8 at first |
| `unconnectedPeerStreams:Array` | Streams that aren't connected to a sender yet (read only) |

One publishes with `new NetStream(connection, NetStream.DIRECT_CONNECTIONS)`, the other plays with
`new NetStream(connection, otherID)`. Without the second argument it is `NetStream.CONNECT_TO_FMS`, by
way of the server.

| Member of `NetStream` | Is |
|---|---|
| `farID:String`, `nearNonce:String`, `farNonce:String` | As above, for the stream (read only) |
| `peerStreams:Array` | The streams of all who watch this one (read only) |
| `onPeerConnect(subscriber:NetStream):Boolean` | Called on `client` when someone wants to watch; `false` refuses |

## GroupSpecifier

Describes a group, and gives the text that `NetGroup` and `NetStream` take.

```as3?loose
var group:GroupSpecifier = new GroupSpecifier("com.example.chat");
group.postingEnabled = true;
group.serverChannelEnabled = true;
var chat:NetGroup = new NetGroup(connection, group.groupspecWithAuthorizations());
```

| Member | Is |
|---|---|
| `new GroupSpecifier(name:String)` | The same name and settings make the same group |
| `postingEnabled:Boolean`, `routingEnabled:Boolean`, `objectReplicationEnabled:Boolean`, `multicastEnabled:Boolean` | What members may do: post, send to one, share pieces, send streams. All `false` at first |
| `serverChannelEnabled:Boolean` | Whether the server helps members find each other |
| `peerToPeerDisabled:Boolean` | Whether players must not connect to each other |
| `ipMulticastMemberUpdatesEnabled:Boolean` | Whether members in the local network find each other |
| `addIPMulticastAddress(address:String, port:* = null, source:String = null):void` | An address in the local network for that |
| `addBootstrapPeer(peerID:String):void` | A first neighbour |
| `makeUnique():void` | Makes a group that nobody else can make |
| `setPostingPassword(password:String = null, salt:String = null):void`, `setPublishPassword(password:String = null, salt:String = null):void` | Who may post, or send streams |
| `groupspecWithAuthorizations():String`, `groupspecWithoutAuthorizations():String`, `authorizations():String` | The text with the passwords, without them, and only they |
| `toString():String` | As `groupspecWithoutAuthorizations()` |
| `GroupSpecifier.encodePostingAuthorization(password:String):String`, `GroupSpecifier.encodePublishAuthorization(password:String):String`, `GroupSpecifier.encodeIPMulticastAddressSpec(address:String, port:* = null, source:String = null):String`, `GroupSpecifier.encodeBootstrapPeerIDSpec(peerID:String):String` | Pieces of such a text, to add to one that you were given (static) |

## NetGroup

`new NetGroup(connection:NetConnection, groupspec:String)` joins a group. News comes as
`NetStatusEvent.NET_STATUS` to the *connection* (`"NetGroup.Connect.Success"`) and then to the group.

| Member | Does |
|---|---|
| `post(message:Object):String` | Sends to all; they get `"NetGroup.Posting.Notify"` with `info.message`. Gives the message's name; two that are the same count as one |
| `sendToAllNeighbors(message:Object):String` | Sends to those directly connected |
| `sendToNeighbor(message:Object, sendMode:String):String` | To the next one or the one before: `NetGroupSendMode.NEXT_INCREASING`, `NEXT_DECREASING` |
| `sendToNearest(message:Object, groupAddress:String):String` | To the member whose address is closest |
| `convertPeerIDToGroupAddress(peerID:String):String` | The address of a player |
| `addNeighbor(peerID:String):Boolean`, `addMemberHint(peerID:String):Boolean` | Tells of another member |
| `close():void` | Leaves the group |
| `estimatedMemberCount:Number`, `neighborCount:Number` | About how many there are; how many are connected (read only) |
| `localCoverageFrom:String`, `localCoverageTo:String` | The range of addresses this member answers for (read only) |
| `receiveMode:String` | `NetGroupReceiveMode.EXACT`: only messages to this address; `NEAREST`: also those to others near |
| `info:NetGroupInfo` | Figures (read only) |

The three `sendTo` methods give a `NetGroupSendResult`: `SENT`, `NO_ROUTE` or `ERROR`. The message
comes with `"NetGroup.SendTo.Notify"`.

To share something large, number its pieces. Those who have some say so, those who want some say
that, and the player asks:

| Member | Does |
|---|---|
| `addHaveObjects(startIndex:Number, endIndex:Number):void`, `removeHaveObjects(startIndex:Number, endIndex:Number):void` | What this member has |
| `addWantObjects(startIndex:Number, endIndex:Number):void`, `removeWantObjects(startIndex:Number, endIndex:Number):void` | What it wants |
| `writeRequestedObject(requestID:int, object:Object):void`, `denyRequestedObject(requestID:int):void` | Answers `"NetGroup.Replication.Request"` |
| `replicationStrategy:String` | `NetGroupReplicationStrategy.RAREST_FIRST` or `LOWEST_FIRST` |

A piece comes with `"NetGroup.Replication.Fetch.Result"`.

`NetGroupInfo` has numbers of bytes a second, all read only: `postingSendDataBytesPerSecond`,
`postingSendControlBytesPerSecond`, `postingReceiveDataBytesPerSecond`,
`postingReceiveControlBytesPerSecond`, `routingSendBytesPerSecond`, `routingReceiveBytesPerSecond`,
`objectReplicationSendBytesPerSecond`, `objectReplicationReceiveBytesPerSecond`; and `toString()`.

## Streams to a group

`new NetStream(connection, groupspec)` publishes to a group, or plays from it.

| Member of `NetStream` | Is |
|---|---|
| `multicastPushNeighborLimit:Number` | To how many neighbours pieces are sent unasked |
| `multicastAvailabilitySendToAll:Boolean`, `multicastAvailabilityUpdatePeriod:Number` | Whether all are told what is there, and how often in seconds |
| `multicastFetchPeriod:Number` | How long to wait before asking for a missing piece |
| `multicastWindowDuration:Number`, `multicastRelayMarginDuration:Number` | How many seconds are kept for others |
| `multicastInfo:NetStreamMulticastInfo` | Figures; `null` for other streams (read only) |

`NetStreamMulticastInfo` has numbers, all read only: bytes a second as `sendDataBytesPerSecond`,
`sendControlBytesPerSecond`, `sendControlBytesPerSecondToServer`, `receiveDataBytesPerSecond`,
`receiveControlBytesPerSecond`, `receiveDataBytesPerSecondFromServer`,
`receiveDataBytesPerSecondFromIPMulticast`; and in all as `bytesPushedToPeers`,
`bytesPushedFromPeers`, `bytesRequestedByPeers`, `bytesRequestedFromPeers`,
`bytesReceivedFromServer`, `bytesReceivedFromIPMulticast`, `fragmentsPushedToPeers`,
`fragmentsPushedFromPeers`, `fragmentsRequestedByPeers`, `fragmentsRequestedFromPeers`,
`fragmentsReceivedFromServer`, `fragmentsReceivedFromIPMulticast`; and `toString()`.
