// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.text.TextRenderer
{
	static var maxLevel:Number;

	static function setAdvancedAntialiasingTable(fontName:String, fontStyle:String, colorType:String, advancedAntialiasingTable:Array):Void;

	// SWF Player 9 additions.
	static var displayMode:String;
}
