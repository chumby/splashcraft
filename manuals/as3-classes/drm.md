# Protected Video

`flash.net.drm` (10.1) is for videos that are encrypted and need a *voucher* from a licence server. A
`NetStream` gets it by itself; these classes do it ahead of time, or ask for a password.
SplashCraft's own player can't play such videos. This page only lists what there is.

| Member of `DRMManager` | Does |
|---|---|
| `DRMManager.getDRMManager():DRMManager` | The only one (static) |
| `DRMManager.isSupported:Boolean` | Whether the player can do it (static, read only) |
| `loadVoucher(contentData:DRMContentData, setting:String):void` | Gets a voucher: `LoadVoucherSetting.ALLOW_SERVER`, `FORCE_REFRESH` or `LOCAL_ONLY` |
| `loadPreviewVoucher(contentData:DRMContentData):void` | One for a preview |
| `authenticate(serverURL:String, domain:String, username:String, password:String):void` | Signs the user in |
| `setAuthenticationToken(serverUrl:String, domain:String, token:ByteArray):void` | The same with a token |

It sends the `DRMStatusEvent`, `DRMErrorEvent`, `DRMAuthenticationCompleteEvent` and
`DRMAuthenticationErrorEvent` of [Kinds of Event](event-types.md).

| Class | Has, read only |
|---|---|
| `DRMContentData` | `serverURL:String`, `authenticationMethod:String`, `licenseID:String`, `domain:String`, `getVoucherAccessInfo():Vector.<VoucherAccessInfo>`; made with `new DRMContentData(rawData:ByteArray = null)` |
| `DRMVoucher` | `voucherStartDate:Date`, `voucherEndDate:Date`, `offlineLeaseStartDate:Date`, `offlineLeaseEndDate:Date`, `playbackTimeWindow:DRMPlaybackTimeWindow`, `policies:Object` |
| `DRMPlaybackTimeWindow` | `period:uint` in seconds, `startDate:Date`, `endDate:Date` |
| `VoucherAccessInfo` | `authenticationMethod:String`, `domain:String`, `displayName:String` |

`authenticationMethod` is `AuthenticationMethod.ANONYMOUS` or `USERNAME_AND_PASSWORD`.
