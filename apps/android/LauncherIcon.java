import java.awt.Graphics2D;
import java.awt.Image;
import java.awt.image.BufferedImage;
import java.io.File;
import javax.imageio.ImageIO;

// Build-time only. The adaptive icon's visible 72dp area is 288px at xxxhdpi.
class LauncherIcon {
    public static void main(String[] args) throws Exception {
        BufferedImage source = ImageIO.read(new File(args[0]));
        if (source == null || source.getWidth() != source.getHeight()) {
            throw new IllegalArgumentException("Expected a square icon.png");
        }
        int size = 288;
        BufferedImage icon = new BufferedImage(size, size, BufferedImage.TYPE_INT_ARGB);
        Graphics2D graphics = icon.createGraphics();
        graphics.drawImage(source.getScaledInstance(size, size, Image.SCALE_AREA_AVERAGING), 0, 0, null);
        graphics.dispose();
        ImageIO.write(icon, "png", new File(args[1]));
    }
}
