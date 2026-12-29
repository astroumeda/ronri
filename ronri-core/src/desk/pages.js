ObjC.import('PDFKit');ObjC.import('AppKit');
function run(a){const d=$.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(a[0])),k=Number(a[2]),first=Number(a[3]),last=Number(a[4]),out=[];
for(let i=first-1;i<Math.min(d.pageCount,last);i++){const p=d.pageAtIndex(i),b=p.boundsForBox(1),w=Math.round(b.size.width*k),h=Math.round(b.size.height*k);
const r=$.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(null,w,h,8,4,true,false,$.NSDeviceRGBColorSpace,0,0);
const c=$.NSGraphicsContext.graphicsContextWithBitmapImageRep(r);$.NSGraphicsContext.setCurrentContext(c);$.NSColor.whiteColor.set;$.NSRectFill($.NSMakeRect(0,0,w,h));
const t=$.NSAffineTransform.transform;t.scaleBy(k);t.concat;p.drawWithBoxToContext(1,c.CGContext);
r.representationUsingTypeProperties(4,$.NSDictionary.dictionary).writeToFileAtomically(a[1]+'-'+(i+1)+'.png',true);out.push([b.size.width,b.size.height]);}
return JSON.stringify(out)}
